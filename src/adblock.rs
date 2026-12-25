use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use wry::{WebView, WebViewExtWindows};

static ADBLOCK_ENABLED: AtomicBool = AtomicBool::new(true);
static BLOCKED_DOMAINS: OnceLock<HashSet<&'static str>> = OnceLock::new();
static SAFE_DOMAINS: OnceLock<HashSet<&'static str>> = OnceLock::new();

pub fn set_enabled(enabled: bool) {
    ADBLOCK_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ADBLOCK_ENABLED.load(Ordering::Relaxed)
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
    let Some(raw_host) = extract_host(uri) else {
        return false;
    };
    let host = raw_host.to_ascii_lowercase();
    if host_matches_set(&host, safe_domains()) {
        return false;
    }
    host_matches_set(&host, blocked_domains())
}

pub fn attach_webview_adblocker(wv: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    };
    use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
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
            if !is_enabled() {
                return Ok(());
            }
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
            if should_block_url(&uri) {
                if let Ok(resp) = env.CreateWebResourceResponse(
                    None,
                    200,
                    w!("OK"),
                    w!("Content-Type: text/plain\r\n"),
                ) {
                    let _ = args.SetResponse(&resp);
                }
            }
            Ok(())
        }));
        let _ = core.add_WebResourceRequested(&handler, &mut token);
    }
}
