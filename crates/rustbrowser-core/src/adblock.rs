// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

/// Returns WebKit UserContentFilter JSON rules for BANYUX Rust Browser's
/// lightweight built-in ad and tracker shield.
///
/// Note: WebKit ContentExtension regexes intentionally avoid `|` disjunctions
/// because WebKit's DFA compiler rejects them.
pub fn content_blocker_rules_json() -> &'static str {
    r#"[
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?doubleclick\\.net[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?googlesyndication\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?google-analytics\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?googletagmanager\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://adservice\\.google\\.",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://connect\\.facebook\\.net[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://analytics\\.tiktok\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://ads\\.twitter\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?taboola\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?outbrain\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?criteo\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?criteo\\.net[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?scorecardresearch\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?hotjar\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": {
      "url-filter": "^https?://([^/]+\\.)?amazon-adsystem\\.com[:/]",
      "load-type": ["third-party"]
    },
    "action": { "type": "block" }
  },
  {
    "trigger": { "url-filter": ".*" },
    "action": {
      "type": "css-display-none",
      "selector": ".adsbygoogle, [id^=\"google_ads_iframe\"], .ad-banner, .sponsored-post"
    }
  }
]"#
}
