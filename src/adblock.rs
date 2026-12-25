/// Fast domain-suffix ad & tracker blocker for Chrime Shield.
/// Never intercepts Google OAuth / Sign-In / Identity endpoints.
const BLOCKED_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "tpc.googlesyndication.com",
    "ads.pubmatic.com",
    "adnxs.com",
    "amazon-adsystem.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "scorecardresearch.com",
    "quantserve.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "fullstory.com",
    "clarity.ms",
    "ads.twitter.com",
    "analytics.tiktok.com",
    "connect.facebook.net",
    "pixel.facebook.com",
    "adroll.com",
    "openx.net",
    "rubiconproject.com",
    "casalemedia.com",
    "moatads.com",
    "chartbeat.com",
    "newrelic.com",
    "bam.nr-data.net",
    "popads.net",
    "propellerads.com",
    "mgid.com",
    "revcontent.com",
    "zedo.com",
    "serving-sys.com",
    "yieldmo.com",
    "mediavine.com",
    "adthrive.com",
    "bidswitch.net",
    "33across.com",
    "sharethrough.com",
    "indexww.com",
    "teads.tv",
    "smartadserver.com",
];

const NEVER_BLOCK_HOSTS: &[&str] = &[
    "accounts.google.com",
    "oauth2.googleapis.com",
    "apis.google.com",
    "ssl.gstatic.com",
    "www.gstatic.com",
    "myaccount.google.com",
    "login.microsoftonline.com",
    "appleid.apple.com",
    "discord.com",
    "github.com",
];

pub fn should_block(raw_url: &str) -> bool {
    if !raw_url.starts_with("http://") && !raw_url.starts_with("https://") {
        return false;
    }
    let Ok(parsed) = url::Url::parse(raw_url) else {
        return false;
    };
    let Some(host_raw) = parsed.host_str() else {
        return false;
    };
    let host = host_raw.to_lowercase();

    for safe in NEVER_BLOCK_HOSTS {
        if host == *safe || host.ends_with(&format!(".{}", safe)) {
            return false;
        }
    }

    for blocked in BLOCKED_DOMAINS {
        if host == *blocked || host.ends_with(&format!(".{}", blocked)) {
            return true;
        }
    }
    false
}
