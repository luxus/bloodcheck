//! Hermetic loopback integration tests for `TradeClient` and `Poe2ScoutClient`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use bargain_trade::{
    Poe2ScoutClient, TradeClient, TradeCredentials, TradeError, TradeQuery, TradeSearchRequest,
    TradeStatusFilter, validate_url,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct MockReply {
    status_line: &'static str,
    headers: Vec<(&'static str, String)>,
    body: String,
}

async fn spawn_mock_server(
    replies: Vec<MockReply>,
) -> (String, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let queue = Arc::new(Mutex::new(VecDeque::from(replies)));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_clone = Arc::clone(&seen);

    let handle = tokio::spawn(async move {
        loop {
            let reply = queue.lock().unwrap().pop_front();
            let Some(reply) = reply else { break };
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut buf = vec![0u8; 8192];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            seen_clone
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buf[..n]).into_owned());

            let mut raw = format!("HTTP/1.1 {}\r\n", reply.status_line);
            for (k, v) in reply.headers {
                raw.push_str(&format!("{k}: {v}\r\n"));
            }
            raw.push_str(&format!(
                "Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                reply.body.len(),
                reply.body
            ));
            let _ = socket.write_all(raw.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });

    (format!("http://{addr}"), seen, handle)
}

fn sample_creds() -> TradeCredentials {
    TradeCredentials {
        poesessid: Some("sess123".into()),
        cf_clearance: Some("cf456".into()),
        user_agent: "BargainTestUA/1.0".into(),
    }
}

fn sample_request() -> TradeSearchRequest {
    TradeSearchRequest::by_price_asc(TradeQuery {
        status: TradeStatusFilter::default(),
        ..TradeQuery::default()
    })
}

#[tokio::test]
async fn search_and_fetch_sends_cookies_and_groups_listings() {
    let search_body = r#"{"id":"q123","result":["a1","a2"],"total":2}"#.to_owned();
    let fetch_body = r#"{
        "result": [
            {"id":"a1","listing":{"indexed":"2026-12-20T12:00:00Z","account":{"name":"alice"},"price":{"type":"~price","amount":15,"currency":"exalted"}}},
            {"id":"a2","listing":{"indexed":"2026-12-20T12:05:00Z","account":{"name":"bob"},"price":{"type":"~price","amount":25,"currency":"exalted"}}}
        ]
    }"#
    .to_owned();

    let (base, seen, server) = spawn_mock_server(vec![
        MockReply {
            status_line: "200 OK",
            headers: vec![
                ("Content-Type", "application/json".into()),
                ("X-Rate-Limit-Policy", "trade-search".into()),
                ("X-Rate-Limit-Rules", "Ip".into()),
                ("X-Rate-Limit-Ip", "5:10:60".into()),
                ("X-Rate-Limit-Ip-State", "1:10:0".into()),
            ],
            body: search_body,
        },
        MockReply {
            status_line: "200 OK",
            headers: vec![("Content-Type", "application/json".into())],
            body: fetch_body,
        },
    ])
    .await;

    let client = TradeClient::with_base_url_for_loopback(base, sample_creds()).unwrap();
    let result = client
        .search_and_fetch("Standard", &sample_request(), 10)
        .await
        .unwrap();

    server.await.unwrap();
    assert_eq!(result.query_id, "q123");
    assert_eq!(result.listings.len(), 2);
    assert_eq!(result.distribution.as_ref().map(|d| d.median), Some(25.0));
    assert_eq!(
        result.browser_url,
        "https://www.pathofexile.com/trade2/search/poe2/Standard/q123"
    );

    let reqs = seen.lock().unwrap();
    let first_lower = reqs[0].to_ascii_lowercase();
    assert!(first_lower.contains("cookie: poesessid=sess123; cf_clearance=cf456"));
    assert!(first_lower.contains("user-agent: bargaintestua/1.0"));
}

#[tokio::test]
async fn cloudflare_403_returns_browser_fallback_error() {
    let (base, _, server) = spawn_mock_server(vec![MockReply {
        status_line: "403 Forbidden",
        headers: vec![
            ("Content-Type", "text/html".into()),
            ("cf-mitigated", "challenge".into()),
        ],
        body: "<html>Just a moment...</html>".into(),
    }])
    .await;

    let client = TradeClient::with_base_url_for_loopback(base, sample_creds()).unwrap();
    let err = client
        .search("Standard", &sample_request())
        .await
        .unwrap_err();
    server.await.unwrap();

    match err {
        TradeError::CloudflareChallenge {
            search_url: Some(url),
        } => {
            assert!(
                url.starts_with("https://www.pathofexile.com/trade2/search/poe2/Standard?q="),
                "unexpected fallback URL: {url}"
            );
            assert!(url.contains("securable"), "missing default status: {url}");
        }
        other => panic!("expected CloudflareChallenge with fallback URL, got {other:?}"),
    }
}

#[tokio::test]
async fn rate_limit_429_waits_and_retries_when_enabled() {
    let (base, seen, server) = spawn_mock_server(vec![
        MockReply {
            status_line: "429 Too Many Requests",
            headers: vec![("Retry-After", "1".into())],
            body: r#"{"error":{"code":3,"message":"Rate limit exceeded"}}"#.into(),
        },
        MockReply {
            status_line: "200 OK",
            headers: vec![("Content-Type", "application/json".into())],
            body: r#"{"id":"q_ok","result":[],"total":0}"#.into(),
        },
    ])
    .await;

    let client = TradeClient::with_base_url_for_loopback(base, sample_creds())
        .unwrap()
        .with_auto_retry_429(true);
    let started = std::time::Instant::now();
    let resp = client.search("Standard", &sample_request()).await.unwrap();
    let elapsed = started.elapsed();

    server.await.unwrap();
    assert_eq!(resp.id, "q_ok");
    assert!(elapsed >= std::time::Duration::from_millis(900));
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn session_401_and_redirect_302_are_handled_strictly() {
    let (base, _, server) = spawn_mock_server(vec![
        MockReply {
            status_line: "401 Unauthorized",
            headers: vec![],
            body: String::new(),
        },
        MockReply {
            status_line: "302 Found",
            headers: vec![("Location", "https://evil.example.com/steal".into())],
            body: String::new(),
        },
    ])
    .await;

    let client = TradeClient::with_base_url_for_loopback(base, sample_creds()).unwrap();
    assert_eq!(
        client
            .search("Standard", &sample_request())
            .await
            .unwrap_err(),
        TradeError::SessionExpired
    );
    let redir_err = client
        .search("Standard", &sample_request())
        .await
        .unwrap_err();
    server.await.unwrap();
    assert!(matches!(redir_err, TradeError::InvalidUrl(_)));
}

#[tokio::test]
async fn url_validation_rejects_userinfo_and_foreign_hosts() {
    assert!(
        validate_url(
            "https://user:pass@www.pathofexile.com/api",
            &["www.pathofexile.com"],
            false
        )
        .is_err()
    );
    assert!(
        validate_url(
            "http://www.pathofexile.com/api",
            &["www.pathofexile.com"],
            false
        )
        .is_err()
    );
    assert!(
        validate_url(
            "https://evil.example.com/api",
            &["www.pathofexile.com"],
            false
        )
        .is_err()
    );
    assert!(
        validate_url(
            "https://www.pathofexile.com/api/trade2/data/leagues",
            &["www.pathofexile.com"],
            false
        )
        .is_ok()
    );
}

#[tokio::test]
async fn poe2scout_parses_history_json() {
    let (base, _, server) = spawn_mock_server(vec![MockReply {
        status_line: "200 OK",
        headers: vec![("Content-Type", "application/json".into())],
        body: r#"{"logs":[{"price":12.5,"time":"2026-12-20T12:00:00Z","quantity":4}]}"#.into(),
    }])
    .await;

    let scout = Poe2ScoutClient::with_base_url_for_loopback(base).unwrap();
    let hist = scout
        .fetch_item_history("Standard", 42, "exalted", 24)
        .await
        .unwrap();
    server.await.unwrap();
    assert_eq!(hist.logs.len(), 1);
    assert!((hist.logs[0].price - 12.5).abs() < f64::EPSILON);
}

#[tokio::test]
async fn travel_to_hideout_posts_token_with_xmlhttprequest_and_requires_session() {
    let (base, seen, server) = spawn_mock_server(vec![
        MockReply {
            status_line: "200 OK",
            headers: vec![("Content-Type", "application/json".into())],
            body: r#"{"success":true}"#.into(),
        },
        MockReply {
            status_line: "401 Unauthorized",
            headers: vec![("Content-Type", "application/json".into())],
            body: r#"{"error":{"message":"Unauthorized"}}"#.into(),
        },
    ])
    .await;

    let unauth = TradeClient::with_base_url_for_loopback(
        &base,
        TradeCredentials {
            poesessid: None,
            cf_clearance: None,
            user_agent: "BargainTestUA/1.0".into(),
        },
    )
    .unwrap();
    let err = unauth
        .travel_to_hideout("secret_tok", None)
        .await
        .unwrap_err();
    assert!(matches!(err, TradeError::SessionExpired));

    let client = TradeClient::with_base_url_for_loopback(&base, sample_creds()).unwrap();
    client
        .travel_to_hideout(
            "secret_tok",
            Some("https://www.pathofexile.com/trade2/search/poe2/Standard/q123"),
        )
        .await
        .unwrap();

    let err401 = client
        .travel_to_hideout("secret_tok", None)
        .await
        .unwrap_err();
    assert!(matches!(err401, TradeError::SessionExpired));

    server.await.unwrap();
    let reqs = seen.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    let req_lower = reqs[0].to_ascii_lowercase();
    assert!(reqs[0].starts_with("POST /api/trade2/whisper HTTP/1.1"));
    assert!(req_lower.contains("x-requested-with: xmlhttprequest"));
    assert!(reqs[0].contains(r#"{"token":"secret_tok"}"#));
}
