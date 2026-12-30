use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;

use wry::{WebView, WebViewExtWindows};

static ADBLOCK_ENABLED: AtomicBool = AtomicBool::new(true);
/// 1 = Standard, 2 = Aggressive, 3 = Strict
static ADBLOCK_LEVEL: AtomicU8 = AtomicU8::new(1);
static BLOCKED_COUNT: AtomicU64 = AtomicU64::new(0);
static BLOCKED_DOMAINS: OnceLock<HashSet<&'static str>> = OnceLock::new();
static AGGRESSIVE_DOMAINS: OnceLock<HashSet<&'static str>> = OnceLock::new();
static SAFE_DOMAINS: OnceLock<HashSet<&'static str>> = OnceLock::new();

pub fn set_enabled(enabled: bool) {
    ADBLOCK_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ADBLOCK_ENABLED.load(Ordering::Relaxed)
}

pub fn set_level(level: u8) {
    ADBLOCK_LEVEL.store(level.clamp(1, 3), Ordering::Relaxed);
}

pub fn get_level() -> u8 {
    ADBLOCK_LEVEL.load(Ordering::Relaxed).clamp(1, 3)
}

pub fn record_blocked() {
    BLOCKED_COUNT.fetch_add(1, Ordering::Relaxed);
}

pub fn blocked_count() -> u64 {
    BLOCKED_COUNT.load(Ordering::Relaxed)
}

fn blocked_domains() -> &'static HashSet<&'static str> {
    BLOCKED_DOMAINS.get_or_init(|| {
        [
            // Google Ads & Tracking
            "doubleclick.net",
            "googlesyndication.com",
            "googleadservices.com",
            "adservice.google.com",
            "pagead2.googlesyndication.com",
            "tpc.googlesyndication.com",
            "ade.googlesyndication.com",
            "fundingchoicesmessages.google.com",
            "google-analytics.com",
            "ssl.google-analytics.com",
            "googletagmanager.com",
            "googletagservices.com",
            // Major Ad Exchanges & DSPs
            "amazon-adsystem.com",
            "adnxs.com",
            "rubiconproject.com",
            "pubmatic.com",
            "openx.net",
            "criteo.com",
            "criteo.net",
            "casalemedia.com",
            "indexww.com",
            "smartadserver.com",
            "triplelift.com",
            "sharethrough.com",
            "yieldmo.com",
            "media.net",
            "contextweb.com",
            "lijit.com",
            "sovrn.com",
            "33across.com",
            "gumgum.com",
            "teads.tv",
            "spotxchange.com",
            "springserve.com",
            "innovid.com",
            "serving-sys.com",
            "adform.net",
            "adcolony.com",
            "applovin.com",
            "unityads.unity3d.com",
            "vungle.com",
            "inmobi.com",
            "chartboost.com",
            "fyber.com",
            "smaato.net",
            "bidswitch.net",
            "ipredictive.com",
            "rlcdn.com",
            "krxd.net",
            "bluekai.com",
            "exelator.com",
            "demdex.net",
            "omtrdc.net",
            "2o7.net",
            "everesttech.net",
            "adobedtm.com",
            // Native & Content Recommendation Ads
            "outbrain.com",
            "taboola.com",
            "mgid.com",
            "revcontent.com",
            "zergnet.com",
            "nativo.com",
            "zemanta.com",
            "dianomi.com",
            "content.ad",
            "adblade.com",
            // Popunder, Redirect & Aggressive Ad Networks
            "popads.net",
            "popcash.net",
            "propellerads.com",
            "propellerclick.com",
            "monetag.com",
            "onclickalgo.com",
            "onclkds.com",
            "adsterra.com",
            "highperformanceformat.com",
            "profitablegatecpm.com",
            "topcreativeformat.com",
            "exoclick.com",
            "exosrv.com",
            "realsrv.com",
            "juicyads.com",
            "trafficjunky.com",
            "trafficjunky.net",
            "trafficfactory.biz",
            "ero-advertising.com",
            "adcash.com",
            "acscdn.com",
            "hilltopads.net",
            "clickadu.com",
            "bidvertiser.com",
            "infolinks.com",
            "adf.ly",
            "bc.vc",
            "sh.st",
            "linkbucks.com",
            "admaven.com",
            "richpush.co",
            "pushame.com",
            "galaksion.com",
            "evadav.com",
            "adspyglass.com",
            "tsyndicate.com",
            "adtng.com",
            // Trackers, Beacons & Session Replay
            "scorecardresearch.com",
            "quantserve.com",
            "chartbeat.com",
            "hotjar.com",
            "hotjar.io",
            "mouseflow.com",
            "crazyegg.com",
            "fullstory.com",
            "logrocket.com",
            "luckyorange.com",
            "inspectlet.com",
            "mixpanel.com",
            "mxpnl.com",
            "segment.io",
            "segment.com",
            "amplitude.com",
            "heapanalytics.com",
            "appsflyer.com",
            "adjust.com",
            "branch.io",
            "kochava.com",
            "singular.net",
            "onesignal.com",
            "pushengage.com",
            "pushwoosh.com",
            "adroll.com",
            "clarity.ms",
            "bat.bing.com",
            "pixel.facebook.com",
            "an.facebook.com",
            "ads-twitter.com",
            "analytics.twitter.com",
            "ads.linkedin.com",
            "px.ads.linkedin.com",
            "analytics.tiktok.com",
            "ads.tiktok.com",
            "ads.pinterest.com",
            "ct.pinterest.com",
            "tr.snapchat.com",
            "sc-static.net",
            "ads.yahoo.com",
            "gemini.yahoo.com",
            // Video & Streaming Pre-roll / VAST / VPAID Ad Networks (always blocked)
            "imasdk.googleapis.com",
            "2mdn.net",
            "s0.2mdn.net",
            "fwmrm.net",
            "spotx.tv",
            "tremorhub.com",
            "vidible.tv",
            "aniview.com",
            "brid.tv",
            "connatix.com",
            "primis.tech",
            "vidoomy.com",
            "jwpltx.com",
            "stickyadstv.com",
            "lkqd.net",
            "lkqd.com",
            "telaria.com",
            "unrulymedia.com",
            "extremereach.io",
            "extreme-reach.io",
            "flashtalking.com",
            "sizmek.com",
            "tidaltv.com",
            "beachfront.com",
            "emxdgt.com",
            "adswizz.com",
            "vlitag.com",
            "adrise.tv",
            "freewheel.tv",
            // Ad Verification & Fraud Trackers
            "moatads.com",
            "doubleverify.com",
            "adsafeprotected.com",
            "iasds01.com",
            "imrworldwide.com",
            "newrelic.com",
            "nr-data.net",
            "bugsnag.com",
            "sentry-cdn.com",
        ]
        .into_iter()
        .collect()
    })
}

fn aggressive_domains() -> &'static HashSet<&'static str> {
    AGGRESSIVE_DOMAINS.get_or_init(|| {
        [
            // Aggressive Banner, Sidebar, Popunder & Adult Ad Servers
            "exdynsrv.com",
            "magsrv.com",
            "trafficstars.com",
            "plugrush.com",
            "adxpansion.com",
            "acint.net",
            "adskeeper.co.uk",
            "adskeeper.com",
            "bidgear.com",
            "clickaine.com",
            "mondiad.com",
            "rollerads.com",
            "a-ads.com",
            "coinzilla.com",
            "bitmedia.io",
            "playwire.com",
            "mediavine.com",
            "adthrive.com",
            "raptive.com",
            "ezoic.net",
            "ezojs.com",
            "snigelweb.com",
            "freestar.com",
            "publift.com",
            "setupad.com",
            "optad360.io",
            "revive-adserver.net",
            "ylx-1.com",
            "ylx-2.com",
            "ylx-3.com",
            "ylx-4.com",
            "adsco.re",
            "trackwilltrk.com",
            "traffichaus.com",
            "thaudray.com",
            "xlirdr.com",
            "xlivrdr.com",
            "mnaspm.com",
            "contentabc.com",
            "aucdn.net",
            "mbsrv2.com",
            "rtmark.net",
            "onmarshtompor.com",
            "twinrdsrv.com",
            "crakrevenue.com",
            "awempire.com",
            "jasmin.com",
            "bngpt.com",
            "doppiocdn.com",
            "stripst.com",
            "mmcdn.com",
            "jerkmate.com",
            "xhamsterlive.com",
            "streamate.com",
            "cam4.com",
            "myfreecams.com",
            "flirt4free.com",
            "imlive.com",
            "ad-maven.com",
            "chaturbate.com",
            "stripchat.com",
            "bongacams.com",
            "livejasmin.com",
        ]
        .into_iter()
        .collect()
    })
}

fn safe_domains() -> &'static HashSet<&'static str> {
    SAFE_DOMAINS.get_or_init(|| {
        [
            "accounts.google.com",
            "apis.google.com",
            "oauth2.googleapis.com",
            "www.gstatic.com",
            "fonts.googleapis.com",
            "fonts.gstatic.com",
            "challenges.cloudflare.com",
            "turnstile.cloudflare.com",
            "www.recaptcha.net",
            "recaptcha.net",
            "hcaptcha.com",
            "js.hcaptcha.com",
            "googlevideo.com",
            "ytimg.com",
            "github.com",
            "githubusercontent.com",
        ]
        .into_iter()
        .collect()
    })
}

fn extract_host(uri: &str) -> Option<&str> {
    let rest = uri.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = host_port.split(':').next()?;
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

fn host_matches_set(host_lower: &str, set: &HashSet<&'static str>) -> bool {
    let mut cur = host_lower;
    loop {
        if set.contains(cur) {
            return true;
        }
        match cur.split_once('.') {
            Some((_, tail)) => cur = tail,
            None => return false,
        }
    }
}

pub fn should_block_url(uri: &str) -> bool {
    should_block_url_at_level(uri, get_level())
}

#[inline]
fn to_ascii_lower_cow(s: &str) -> Cow<'_, str> {
    if s.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(s.to_ascii_lowercase())
    } else {
        Cow::Borrowed(s)
    }
}

pub fn should_block_url_at_level(uri: &str, level: u8) -> bool {
    let Some(raw_host) = extract_host(uri) else {
        return false;
    };
    let host = to_ascii_lower_cow(raw_host);
    if host_matches_set(&host, safe_domains()) {
        return false;
    }
    if host_matches_set(&host, blocked_domains()) {
        return true;
    }
    let lower_uri = to_ascii_lower_cow(uri);
    const VIDEO_AD_PATTERNS: &[&str] = &[
        "/vast",
        "/vpaid",
        "/vmap",
        "/preroll",
        "/midroll",
        "/postroll",
        "vast.xml",
        "vmap.xml",
        "ad_tag=",
        "adtag=",
        "ima3.js",
        "vast.js",
        "vpaid.js",
        "/api/stats/ads",
        "/get_midroll_info",
        "/player/ad_break",
        "/ptracking",
        "/video-ads",
        "/rest/2.0/pcs/adx",
    ];
    if VIDEO_AD_PATTERNS.iter().any(|p| lower_uri.contains(p)) {
        return true;
    }
    if level >= 2 {
        if host_matches_set(&host, aggressive_domains()) {
            return true;
        }
        const L2_PATTERNS: &[&str] = &[
            "/adserver",
            "/ad-banner",
            "/popunder",
            "/pop.js",
            "/ads.js",
            "/adframe",
            "/adrotate",
            "/pagead/",
            "exoclick",
            "trafficjunky",
            "juicyads",
        ];
        if L2_PATTERNS.iter().any(|p| lower_uri.contains(p)) {
            return true;
        }
        if level >= 3 {
            const L3_HOST_PREFIXES: &[&str] = &[
                "ads.",
                "ad.",
                "adserver.",
                "adservice.",
                "adcdn.",
                "adimg.",
                "adtrack.",
                "static-ads.",
                "cdn-ads.",
                "syndication.",
                "banner.",
                "banners.",
                "pop.",
                "pops.",
                "promo.",
                "tracker.",
                "track.",
                "telemetry.",
                "metrics.",
                "pixel.",
                "beacon.",
            ];
            if L3_HOST_PREFIXES.iter().any(|p| host.starts_with(p)) {
                return true;
            }
            const L3_PATTERNS: &[&str] = &[
                "/ads/",
                "/ad/",
                "/ad-",
                "_ad_",
                "/banner/",
                "/banners/",
                "/sponsor/",
                "/sponsored/",
                "/promo/",
                "/affiliate/",
                "/clicktrack",
                "/tracker.",
                "/pixel.",
                "/beacon.",
                "/analytics.",
                "/ad_iframe",
                "/ad_banner",
                "/exo/",
                "/pop/",
            ];
            if L3_PATTERNS.iter().any(|p| lower_uri.contains(p)) {
                return true;
            }
        }
    }
    false
}

pub fn attach_webview_adblocker(wv: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    };
    use webview2_com::{
        take_pwstr, WebResourceRequestedEventHandler, WebResourceResponseReceivedEventHandler,
    };
    use windows::core::{w, Interface};

    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Ok(core2) = core.cast::<ICoreWebView2_2>() else {
            return;
        };
        let Ok(env) = core2.Environment() else {
            return;
        };

        let _ = core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);

        let mut token = std::mem::zeroed();
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
            if args.ResourceContext(&mut ctx).is_ok()
                && ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
            {
                return Ok(());
            }
            let Ok(req) = args.Request() else {
                return Ok(());
            };
            let mut uri_pw = windows::core::PWSTR::null();
            if req.Uri(&mut uri_pw).is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_pw);
            if is_enabled() && should_block_url(&uri) {
                record_blocked();
                if let Ok(resp) = env.CreateWebResourceResponse(
                    None,
                    200,
                    w!("OK"),
                    w!("Content-Type: text/plain\r\n"),
                ) {
                    let _ = args.SetResponse(&resp);
                }
                return Ok(());
            }
            let referer = req
                .Headers()
                .ok()
                .and_then(|hdrs| {
                    let mut ref_pw = windows::core::PWSTR::null();
                    hdrs.GetHeader(w!("Referer"), &mut ref_pw)
                        .ok()
                        .map(|_| take_pwstr(ref_pw))
                })
                .unwrap_or_default();
            crate::download_bridge::record_sniffed_media(&uri, "", &referer);
            Ok(())
        }));
        let _ = core.add_WebResourceRequested(&handler, &mut token);

        // Also inspect response Content-Type to catch obfuscated HLS/DASH/MP4 streams (e.g. voe.sx, filemoon)
        let mut resp_token = std::mem::zeroed();
        let resp_handler = WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let Ok(resp) = args.Response() else {
                return Ok(());
            };
            let Ok(hdrs) = resp.Headers() else {
                return Ok(());
            };
            let mut ct_pw = windows::core::PWSTR::null();
            if hdrs.GetHeader(w!("Content-Type"), &mut ct_pw).is_err() {
                return Ok(());
            }
            let ct = take_pwstr(ct_pw).to_ascii_lowercase();
            let kind = if ct.contains("mpegurl") {
                Some("HLS")
            } else if ct.contains("dash+xml") {
                Some("DASH")
            } else if ct.starts_with("video/") && !ct.contains("mp2t") {
                Some("MP4")
            } else {
                None
            };
            if let Some(k) = kind {
                if let Ok(req) = args.Request() {
                    let mut uri_pw = windows::core::PWSTR::null();
                    if req.Uri(&mut uri_pw).is_ok() {
                        let uri = take_pwstr(uri_pw);
                        let referer = req
                            .Headers()
                            .ok()
                            .and_then(|rh| {
                                let mut ref_pw = windows::core::PWSTR::null();
                                rh.GetHeader(w!("Referer"), &mut ref_pw)
                                    .ok()
                                    .map(|_| take_pwstr(ref_pw))
                            })
                            .unwrap_or_default();
                        crate::download_bridge::record_sniffed_media_with_kind(&uri, "", &referer, k);
                    }
                }
            }
            Ok(())
        }));
        let _ = core2.add_WebResourceResponseReceived(&resp_handler, &mut resp_token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adblock_levels_and_safe_domains() {
        // Safe domains never blocked even at Strict (level 3)
        assert!(!should_block_url_at_level("https://accounts.google.com/signin", 3));
        assert!(!should_block_url_at_level("https://r1---sn.googlevideo.com/videoplayback", 3));
        assert!(!should_block_url_at_level("https://challenges.cloudflare.com/cdn-cgi/challenge", 3));

        // Level 1: Standard blocks core ad domains & video VAST/preroll/IMA SDK
        assert!(should_block_url_at_level("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", 1));
        assert!(should_block_url_at_level("https://cdn.example.com/vast/preroll.xml", 1));
        assert!(should_block_url_at_level("https://imasdk.googleapis.com/js/sdkloader/ima3.js", 1));
        assert!(should_block_url_at_level("https://www.youtube.com/youtubei/v1/player/ad_break", 1));

        // Level 2: Aggressive blocks expanded ad networks & banner/pop paths
        assert!(should_block_url_at_level("https://cdn.example.com/adserver/banner.js", 2));
        assert!(!should_block_url_at_level("https://ads.randomsite.com/img.png", 2));

        // Level 3: Strict blocks ads./tracker./banner. subdomains & promo paths
        assert!(should_block_url_at_level("https://ads.randomsite.com/img.png", 3));
        assert!(should_block_url_at_level("https://example.com/banners/side.jpg", 3));
        assert!(!should_block_url_at_level("https://example.com/watch?v=123", 3));
    }
}
