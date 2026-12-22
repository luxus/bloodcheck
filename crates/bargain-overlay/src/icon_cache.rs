//! Lazy in-memory + disk-cached PoE 2 item and currency icon manager backed by `rune::ImageCache`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

use anomaly_rune_ui::Paint;
use bargain_trade::{
    EconomyEntry, EconomySnapshot, IconCacheStore, build_icon_client, fetch_icon_bytes,
};
use rune::{El, Image, ImageCache, ImageLimits, OverlayHandle, Pixels, SurfaceFit, el};
use rune_kit::Skeleton;

use crate::state::OverlayState;

const MAX_ICON_BATCH: usize = 48;
const PREFETCH_CURRENCIES: &[&str] = &[
    "Divine Orb",
    "Exalted Orb",
    "Chaos Orb",
    "Regal Orb",
    "Orb of Alchemy",
    "Orb of Transmutation",
    "Orb of Augmentation",
    "Mirror of Kalandra",
];

/// Maps short GGG `trade2` currency IDs to canonical `poe.ninja` economy entry names.
#[must_use]
pub fn currency_name_for_id(id: &str) -> Option<&'static str> {
    match id {
        "divine" => Some("Divine Orb"),
        "exalted" => Some("Exalted Orb"),
        "chaos" => Some("Chaos Orb"),
        "regal" => Some("Regal Orb"),
        "alchemy" => Some("Orb of Alchemy"),
        "transmute" => Some("Orb of Transmutation"),
        "aug" => Some("Orb of Augmentation"),
        "mirror" => Some("Mirror of Kalandra"),
        "vaal" | "vaals" => Some("Vaal Orb"),
        "annul" => Some("Orb of Annulment"),
        "chance" => Some("Orb of Chance"),
        _ => None,
    }
}

/// Returns a human-readable full currency name for hover tooltips.
#[must_use]
pub fn currency_display_name(id: &str) -> &str {
    currency_name_for_id(id).unwrap_or(id)
}

/// Looks up the validated CDN icon URL for a GGG `trade2` currency ID in `snapshot`.
#[must_use]
pub fn currency_icon_url<'a>(
    snapshot: Option<&'a EconomySnapshot>,
    currency_id: &str,
) -> Option<&'a str> {
    let snap = snapshot?;
    let name = currency_name_for_id(currency_id)?;
    snap.lookup(name, None)?.icon_url.as_deref()
}

/// Non-blocking icon store owned by `OverlayState`.
pub struct IconStore {
    cache: Option<ImageCache>,
    images: HashMap<String, Image>,
    direct_pixels: HashMap<String, Pixels>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    fetcher: Option<mpsc::Sender<Vec<String>>>,
}

impl Default for IconStore {
    fn default() -> Self {
        Self::new()
    }
}

impl IconStore {
    /// Creates an empty icon store (lazy `ImageCache` initialized on first image insert or via [`Self::attach_waker`]).
    #[must_use]
    pub fn new() -> Self {
        Self {
            cache: None,
            images: HashMap::new(),
            direct_pixels: HashMap::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            fetcher: None,
        }
    }

    /// Attaches a UI wake callback so `rune::ImageCache` repaints as soon as an icon finishes decoding.
    pub fn attach_waker(&mut self, waker: rune::Waker) {
        self.cache = Some(ImageCache::new(waker).with_default_limits(icon_limits()));
    }

    /// Returns decoded `Pixels` for `url` when available.
    #[must_use]
    pub fn pixels(&self, url: &str) -> Option<&Pixels> {
        if let Some(px) = self.direct_pixels.get(url) {
            return Some(px);
        }
        let img = self.images.get(url)?;
        if matches!(img.size(), Some([w, h]) if w > 0 && h > 0) {
            Some(img.pixels())
        } else {
            None
        }
    }

    /// Stores pre-decoded `Pixels` directly (used by synchronous headless previews).
    #[cfg(debug_assertions)]
    pub fn insert_pixels(&mut self, url: String, pixels: Pixels) {
        self.direct_pixels.insert(url, pixels);
    }

    /// Registers encoded PNG/WebP icon bytes for asynchronous decoding inside `rune::ImageCache`.
    pub fn insert_encoded(&mut self, url: String, bytes: Vec<u8>) {
        self.in_flight.remove(&url);
        let cache = self.cache.get_or_insert_with(|| {
            ImageCache::new(Arc::new(|| {})).with_default_limits(icon_limits())
        });
        let img = cache.load_with_limits(bytes, icon_limits());
        self.images.insert(url, img);
    }

    /// Marks `url` as failed for the current session so we don't spam retries on broken CDN links.
    pub fn mark_failed(&mut self, url: String) {
        self.in_flight.remove(&url);
        self.failed.insert(url);
    }

    /// Returns `true` when `url` failed to fetch or decode during this session.
    #[must_use]
    pub fn is_failed(&self, url: &str) -> bool {
        self.failed.contains(url)
    }

    /// Returns `true` when `url` has not been loaded, failed, or queued yet.
    #[must_use]
    pub fn is_unrequested(&self, url: &str) -> bool {
        !self.images.contains_key(url)
            && !self.direct_pixels.contains_key(url)
            && !self.in_flight.contains(url)
            && !self.failed.contains(url)
    }

    /// Claims up to [`MAX_ICON_BATCH`] uncached, non-in-flight URLs for background fetching.
    pub fn claim_missing(&mut self, urls: impl IntoIterator<Item = String>) -> Vec<String> {
        let mut claimed = Vec::new();
        for url in urls {
            if claimed.len() >= MAX_ICON_BATCH {
                break;
            }
            if !self.is_unrequested(&url) {
                continue;
            }
            self.in_flight.insert(url.clone());
            claimed.push(url);
        }
        claimed
    }

    /// Sends `urls` to the persistent background icon worker, spawning it lazily on first use.
    pub fn enqueue_fetch(&mut self, urls: Vec<String>, overlay: OverlayHandle<OverlayState>) {
        if urls.is_empty() {
            return;
        }
        if let Some(tx) = &self.fetcher {
            match tx.send(urls) {
                Ok(()) => return,
                Err(send_err) => {
                    self.spawn_worker(send_err.0, overlay);
                    return;
                }
            }
        }
        self.spawn_worker(urls, overlay);
    }

    fn spawn_worker(&mut self, initial: Vec<String>, overlay: OverlayHandle<OverlayState>) {
        let (tx, rx) = mpsc::channel::<Vec<String>>();
        let _ = tx.send(initial);
        self.fetcher = Some(tx);
        thread::spawn(move || {
            run_icon_fetch_worker(&rx, &overlay);
        });
    }
}

fn icon_limits() -> ImageLimits {
    ImageLimits::new()
        .with_max_side(512)
        .with_max_alloc(4 * 1024 * 1024)
        .with_max_encoded_bytes(512 * 1024)
        .with_first_frame_only(true)
}

/// Renders an aspect-ratio-preserving icon element with a hover tooltip when `pixels` is loaded.
#[must_use]
pub fn icon_el_help(pixels: Option<&Pixels>, size: f32, help: &str) -> Option<El> {
    let px = pixels?;
    Some(
        el().size(size, size)
            .min_w(size)
            .min_h(size)
            .hit()
            .help(help.to_owned())
            .pixels_fit(px, SurfaceFit::Fit),
    )
}

fn icon_skeleton(size: f32, circle: bool, p: Paint) -> El {
    let base = if circle {
        Skeleton::new().circle(size)
    } else {
        Skeleton::new().size(size, size).radius(p.m.radii.sm)
    };
    base.color(p.k.c.layer_02)
        .build(p.k)
        .min_w(size)
        .min_h(size)
}

/// Renders an icon when decoded, or a pulsing square skeleton while `url` is still loading.
#[must_use]
pub fn icon_el_or_skeleton(
    state: &OverlayState,
    url: Option<&str>,
    size: f32,
    help: &str,
    p: Paint,
) -> Option<El> {
    let u = url?;
    if let Some(px) = state.icons.pixels(u) {
        return icon_el_help(Some(px), size, help);
    }
    if state.icons.is_failed(u) {
        None
    } else {
        Some(icon_skeleton(size, false, p))
    }
}

/// Renders a fixed-size icon slot with a pulsing skeleton while loading so row text never jumps.
#[must_use]
pub fn icon_slot_or_skeleton(
    state: &OverlayState,
    url: Option<&str>,
    size: f32,
    help: &str,
    p: Paint,
) -> El {
    icon_el_or_skeleton(state, url, size, help, p)
        .unwrap_or_else(|| el().size(size, size).min_w(size).min_h(size))
}

/// Renders an icon + amount pair (`28 [orb]`) with a full currency name hover tooltip.
/// Shows a pulsing circular skeleton while the icon loads, falling back to compact text on failure.
#[must_use]
pub fn currency_amount_el(
    state: &OverlayState,
    currency_id: &str,
    amount: &str,
    icon_size: f32,
    font: rune::TextStyle,
    color: rune::Color,
    p: Paint,
) -> El {
    let url = currency_icon_url(state.economy_snapshot.as_deref(), currency_id);
    let icon_pixels = url.and_then(|u| state.icons.pixels(u));
    let full_name = currency_display_name(currency_id);
    if let Some(img) = icon_el_help(icon_pixels, icon_size, full_name) {
        rune::row()
            .gap(4.0)
            .center_y()
            .hit()
            .help(full_name.to_owned())
            .child(rune::text(amount.to_owned()).font(font).color(color))
            .child(img)
    } else if url.is_some_and(|u| !state.icons.is_failed(u)) {
        rune::row()
            .gap(4.0)
            .center_y()
            .hit()
            .help(full_name.to_owned())
            .child(rune::text(amount.to_owned()).font(font).color(color))
            .child(icon_skeleton(icon_size, true, p))
    } else {
        rune::text(format!(
            "{amount} {}",
            crate::theme::short_currency(currency_id)
        ))
        .font(font)
        .color(color)
        .help(full_name.to_owned())
    }
}

/// Renders a right-aligned fixed-width amount next to a currency icon so icons align vertically.
/// Shows a pulsing circular skeleton while the icon loads, falling back to compact text on failure.
#[allow(
    clippy::too_many_arguments,
    reason = "aligned currency cell borrows style, width, icon size, and theme paint"
)]
#[must_use]
pub fn currency_amount_aligned_el(
    state: &OverlayState,
    currency_id: &str,
    amount: &str,
    amount_width: f32,
    icon_size: f32,
    font: rune::TextStyle,
    color: rune::Color,
    p: Paint,
) -> El {
    let num_box = rune::row()
        .w(amount_width)
        .min_w(amount_width)
        .justify_end()
        .center_y()
        .child(rune::text(amount.to_owned()).font(font).color(color));
    let url = currency_icon_url(state.economy_snapshot.as_deref(), currency_id);
    let icon_pixels = url.and_then(|u| state.icons.pixels(u));
    let full_name = currency_display_name(currency_id);
    if let Some(img) = icon_el_help(icon_pixels, icon_size, full_name) {
        rune::row()
            .gap(5.0)
            .center_y()
            .hit()
            .help(full_name.to_owned())
            .child(num_box)
            .child(img)
    } else if url.is_some_and(|u| !state.icons.is_failed(u)) {
        rune::row()
            .gap(5.0)
            .center_y()
            .hit()
            .help(full_name.to_owned())
            .child(num_box)
            .child(icon_skeleton(icon_size, true, p))
    } else {
        rune::row()
            .gap(4.0)
            .center_y()
            .help(full_name.to_owned())
            .child(num_box)
            .child(
                rune::text(crate::theme::short_currency(currency_id).to_owned())
                    .font(font)
                    .color(color),
            )
    }
}

/// Claims uncached icon URLs from `urls` and enqueues them on the persistent icon worker.
pub fn request_icons(state: &mut OverlayState, urls: impl IntoIterator<Item = String>) {
    let Some(overlay) = state.overlay.clone() else {
        return;
    };
    let missing = state.icons.claim_missing(urls);
    if !missing.is_empty() {
        state.icons.enqueue_fetch(missing, overlay);
    }
}

/// Collects the icon URL for the active item plus any currency icon URLs used in its search results.
#[must_use]
pub fn active_check_icon_urls(
    active: &crate::state::ActiveCheck,
    snapshot: Option<&EconomySnapshot>,
) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(url) = active.economy.as_ref().and_then(|e| e.icon_url.clone()) {
        urls.push(url);
        for cur in ["exalted", "chaos", "divine"] {
            if let Some(cur_url) = currency_icon_url(snapshot, cur) {
                urls.push(cur_url.to_owned());
            }
        }
    }
    if let crate::state::SearchOutcome::Results(result) = &active.outcome {
        if let Some(dist) = &result.distribution
            && let Some(url) = currency_icon_url(snapshot, &dist.currency)
        {
            urls.push(url.to_owned());
        }
        for listing in &result.listings {
            if let Some(url) = currency_icon_url(snapshot, &listing.currency) {
                urls.push(url.to_owned());
            }
        }
    }
    urls
}

/// Collects common currency icon URLs from `snapshot` for eager background prefetching.
#[must_use]
pub fn common_currency_icon_urls(snapshot: &EconomySnapshot) -> Vec<String> {
    PREFETCH_CURRENCIES
        .iter()
        .filter_map(|name| {
            snapshot
                .lookup(name, None)
                .and_then(|entry| entry.icon_url.clone())
        })
        .collect()
}

/// Collects unique icon URLs from an iterator of economy entries.
#[must_use]
pub fn entry_icon_urls<'a>(entries: impl IntoIterator<Item = &'a EconomyEntry>) -> Vec<String> {
    entries
        .into_iter()
        .filter_map(|entry| entry.icon_url.clone())
        .collect()
}

/// Worker body: persistent icon cache + HTTPS CDN fetcher reusing one Tokio runtime and HTTP client.
fn run_icon_fetch_worker(rx: &mpsc::Receiver<Vec<String>>, overlay: &OverlayHandle<OverlayState>) {
    let mut runtime: Option<tokio::runtime::Runtime> = None;
    let mut client = None;

    while let Ok(first_batch) = rx.recv() {
        let batch = drain_dedup_batches(first_batch, rx);
        let missing_remote = serve_cached_icons(&batch, overlay);
        if missing_remote.is_empty() {
            continue;
        }
        if runtime.is_none() {
            match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => runtime = Some(rt),
                Err(err) => {
                    eprintln!("bargain_poe2 icon tokio init warning: {err}");
                    mark_batch_failed(&missing_remote, overlay);
                    continue;
                }
            }
        }
        if client.is_none() {
            match build_icon_client() {
                Ok(c) => client = Some(c),
                Err(err) => {
                    eprintln!("bargain_poe2 icon client init warning: {err}");
                    mark_batch_failed(&missing_remote, overlay);
                    continue;
                }
            }
        }
        let (Some(rt), Some(http)) = (runtime.as_ref(), client.as_ref()) else {
            mark_batch_failed(&missing_remote, overlay);
            continue;
        };
        for url in missing_remote {
            match rt.block_on(fetch_icon_bytes(http, &url)) {
                Ok(bytes) => {
                    let _ = IconCacheStore::save_cached(&url, &bytes);
                    let owned = url.clone();
                    overlay.update(move |state, _| {
                        state.icons.insert_encoded(owned, bytes);
                    });
                }
                Err(err) => {
                    eprintln!("bargain_poe2 icon fetch warning ({url}): {err}");
                    let owned = url.clone();
                    overlay.update(move |state, _| {
                        state.icons.mark_failed(owned);
                    });
                }
            }
        }
    }
}

fn drain_dedup_batches(first_batch: Vec<String>, rx: &mpsc::Receiver<Vec<String>>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut batch = Vec::new();
    for url in first_batch {
        if seen.insert(url.clone()) {
            batch.push(url);
        }
    }
    while let Ok(extra) = rx.try_recv() {
        for url in extra {
            if seen.insert(url.clone()) {
                batch.push(url);
            }
        }
    }
    batch
}

fn serve_cached_icons(urls: &[String], overlay: &OverlayHandle<OverlayState>) -> Vec<String> {
    let mut missing_remote = Vec::new();
    for url in urls {
        if let Some(bytes) = IconCacheStore::load_cached(url) {
            let owned = url.clone();
            overlay.update(move |state, _| {
                state.icons.insert_encoded(owned, bytes);
            });
        } else {
            missing_remote.push(url.clone());
        }
    }
    missing_remote
}

fn mark_batch_failed(urls: &[String], overlay: &OverlayHandle<OverlayState>) {
    let failed = urls.to_vec();
    overlay.update(move |state, _| {
        for url in failed {
            state.icons.mark_failed(url);
        }
    });
}
