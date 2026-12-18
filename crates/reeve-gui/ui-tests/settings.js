// Written by `REEVE_BLESS=1 cargo test -p reeve-gui settings_page` (src/bridge.rs):
// the Settings area the controller sends.
const SETTINGS_AREA = {
  "appearance": {
    "animate": true,
    "choices": [
      {
        "about": "Omarchy's current theme when present; else Slate",
        "id": "auto",
        "label": "Auto",
        "look": {
          "animate": true,
          "palette": null,
          "theme": "auto"
        }
      },
      {
        "about": "cool near-black, sky accents",
        "id": "slate",
        "label": "Slate",
        "look": {
          "animate": true,
          "palette": null,
          "theme": "slate"
        }
      },
      {
        "about": "warm charcoal, the ledger's",
        "id": "ink",
        "label": "Ink",
        "look": {
          "animate": true,
          "palette": null,
          "theme": "ink"
        }
      },
      {
        "about": "deep navy and brass, the original",
        "id": "brass",
        "label": "Brass",
        "look": {
          "animate": true,
          "palette": null,
          "theme": "brass"
        }
      },
      {
        "about": "dark text on a light ground",
        "id": "light",
        "label": "Light",
        "look": {
          "animate": true,
          "palette": null,
          "theme": "light"
        }
      },
      {
        "about": "the strongest contrast; emphasis by weight",
        "id": "high-contrast",
        "label": "High contrast",
        "look": {
          "animate": true,
          "palette": null,
          "theme": "high-contrast"
        }
      },
      {
        "about": "not found on this machine: shows as auto",
        "id": "omarchy",
        "label": "Omarchy",
        "look": {
          "animate": true,
          "palette": null,
          "theme": "auto"
        }
      }
    ],
    "fallback": null,
    "mouse": true,
    "note": null,
    "theme": "auto"
  },
  "auto_undo": false,
  "connections": [
    {
      "active": false,
      "base_url": "https://api.anthropic.com/v1",
      "key": null,
      "kind": "anthropic",
      "model": "claude-opus-5-5",
      "name": "anthropic",
      "status": null
    },
    {
      "active": false,
      "base_url": "https://api.openai.com/v1",
      "key": null,
      "kind": "openai",
      "model": "gpt-5-mini",
      "name": "openai",
      "status": null
    },
    {
      "active": false,
      "base_url": "https://openrouter.ai/api/v1",
      "key": null,
      "kind": "openrouter",
      "model": "anthropic/claude-sonnet-5",
      "name": "openrouter",
      "status": null
    }
  ],
  "drafter_models": null,
  "focus": "connections",
  "form": {
    "confirm": null,
    "fields": [
      {
        "about": "Sent to OpenRouter and Anthropic: more thinking costs more",
        "choices": [
          [
            "default",
            "the provider's own"
          ],
          [
            "low",
            "low"
          ],
          [
            "medium",
            "medium"
          ],
          [
            "high",
            "high"
          ]
        ],
        "key": "reasoning",
        "kind": "choice",
        "label": "Reasoning effort",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "connections",
        "step": null,
        "unit": "",
        "value": "medium"
      },
      {
        "about": "anthropic",
        "choices": [],
        "key": "connection:anthropic",
        "kind": "text",
        "label": "anthropic",
        "max": null,
        "min": null,
        "placeholder": "http(s)://host/v1",
        "removable": true,
        "section": "connections",
        "step": null,
        "unit": "",
        "value": "https://api.anthropic.com/v1"
      },
      {
        "about": "openai",
        "choices": [],
        "key": "connection:openai",
        "kind": "text",
        "label": "openai",
        "max": null,
        "min": null,
        "placeholder": "http(s)://host/v1",
        "removable": true,
        "section": "connections",
        "step": null,
        "unit": "",
        "value": "https://api.openai.com/v1"
      },
      {
        "about": "openrouter · in use",
        "choices": [],
        "key": "connection:openrouter",
        "kind": "text",
        "label": "openrouter",
        "max": null,
        "min": null,
        "placeholder": "http(s)://host/v1",
        "removable": true,
        "section": "connections",
        "step": null,
        "unit": "",
        "value": "https://openrouter.ai/api/v1"
      },
      {
        "about": "File writes, edits and moves Reeve keeps a copy of. System changes still ask",
        "choices": [],
        "key": "approvals.undoable",
        "kind": "toggle",
        "label": "Undoable changes run without asking",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "approvals",
        "step": null,
        "unit": "",
        "value": "off"
      },
      {
        "about": "In memory only, gone when Reeve quits; 0 asks every step. From the next start",
        "choices": [],
        "key": "approvals.password_minutes",
        "kind": "number",
        "label": "Remember sudo's password for",
        "max": 120.0,
        "min": 0.0,
        "placeholder": "",
        "removable": false,
        "section": "approvals",
        "step": 1.0,
        "unit": "min",
        "value": "5"
      },
      {
        "about": "A snapper pre/post pair, where snapper has a config for /",
        "choices": [],
        "key": "snapshots.enabled",
        "kind": "toggle",
        "label": "Snapshots around root changes",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "approvals",
        "step": null,
        "unit": "",
        "value": "on"
      },
      {
        "about": "Stops a session at this much; 0 is no cap",
        "choices": [],
        "key": "spend.session_usd",
        "kind": "number",
        "label": "Session cap",
        "max": 10000.0,
        "min": 0.0,
        "placeholder": "",
        "removable": false,
        "section": "spend",
        "step": 0.5,
        "unit": "$",
        "value": "0"
      },
      {
        "about": "Stops all of Reeve's work, the observer's too, for the day; 0 is no cap",
        "choices": [],
        "key": "spend.daily_usd",
        "kind": "number",
        "label": "Daily cap",
        "max": 10000.0,
        "min": 0.0,
        "placeholder": "",
        "removable": false,
        "section": "spend",
        "step": 0.5,
        "unit": "$",
        "value": "5"
      },
      {
        "about": "Stops all of Reeve's work for the month; 0 is no cap",
        "choices": [],
        "key": "spend.monthly_usd",
        "kind": "number",
        "label": "Monthly cap",
        "max": 10000.0,
        "min": 0.0,
        "placeholder": "",
        "removable": false,
        "section": "spend",
        "step": 0.5,
        "unit": "$",
        "value": "0"
      },
      {
        "about": "The spend panel warns once a session passes this",
        "choices": [],
        "key": "spend.warn_usd",
        "kind": "number",
        "label": "Warn past",
        "max": 10000.0,
        "min": 0.0,
        "placeholder": "",
        "removable": false,
        "section": "spend",
        "step": 0.5,
        "unit": "$",
        "value": "1"
      },
      {
        "about": "$ per million tokens: input / output [/ cache read / cache write]",
        "choices": [],
        "key": "pricing:my/model",
        "kind": "text",
        "label": "Price of my/model",
        "max": null,
        "min": null,
        "placeholder": "input / output",
        "removable": true,
        "section": "spend",
        "step": null,
        "unit": "",
        "value": "0.5 / 1.5"
      },
      {
        "about": "For a model with no live price: its id, then $ per million in and out",
        "choices": [],
        "key": "pricing:+",
        "kind": "text",
        "label": "A model's price",
        "max": null,
        "min": null,
        "placeholder": "e.g. my-model 0.5 1.5",
        "removable": false,
        "section": "spend",
        "step": null,
        "unit": "",
        "value": ""
      },
      {
        "about": "A company, a project, a name: masked everywhere, comma-separated",
        "choices": [],
        "key": "privacy.terms",
        "kind": "text",
        "label": "Your own words to mask",
        "max": null,
        "min": null,
        "placeholder": "e.g. acme, project-x",
        "removable": false,
        "section": "privacy",
        "step": null,
        "unit": "",
        "value": ""
      },
      {
        "about": "A desktop notification when a proposed fix is drafted, or an order needs you",
        "choices": [],
        "key": "observer.notify",
        "kind": "toggle",
        "label": "Notify when a fix is ready",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": null,
        "unit": "",
        "value": "on"
      },
      {
        "about": "Off: findings wait in Findings",
        "choices": [],
        "key": "observer.notify_findings",
        "kind": "toggle",
        "label": "Notify for findings too",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": null,
        "unit": "",
        "value": "off"
      },
      {
        "about": "New ones in between share it",
        "choices": [],
        "key": "observer.notify_every_minutes",
        "kind": "number",
        "label": "At most one findings notification every",
        "max": 1440.0,
        "min": 1.0,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": 1.0,
        "unit": "min",
        "value": "5"
      },
      {
        "about": "Of a disk used; 7 points more is critical",
        "choices": [],
        "key": "observer.disk_warn",
        "kind": "number",
        "label": "Disk warning at",
        "max": 99.0,
        "min": 50.0,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": 1.0,
        "unit": "%",
        "value": "90"
      },
      {
        "about": "This mount's own level",
        "choices": [],
        "key": "disk_warn:/home",
        "kind": "number",
        "label": "Disk warning for /home",
        "max": 99.0,
        "min": 50.0,
        "placeholder": "",
        "removable": true,
        "section": "observer",
        "step": 1.0,
        "unit": "%",
        "value": "95"
      },
      {
        "about": "A mount point and a percentage",
        "choices": [],
        "key": "disk_warn:+",
        "kind": "text",
        "label": "A mount's own level",
        "max": null,
        "min": null,
        "placeholder": "e.g. /home 95",
        "removable": false,
        "section": "observer",
        "step": null,
        "unit": "",
        "value": ""
      },
      {
        "about": "When it stays there",
        "choices": [],
        "key": "observer.temp_warn",
        "kind": "number",
        "label": "CPU temperature warning at",
        "max": 120.0,
        "min": 40.0,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": 1.0,
        "unit": "°C",
        "value": "90"
      },
      {
        "about": "Read-only commands on first run and weekly, so Reeve knows the machine",
        "choices": [],
        "key": "memory.survey",
        "kind": "toggle",
        "label": "Survey this machine",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": null,
        "unit": "",
        "value": "on"
      },
      {
        "about": "One model call when a session ends",
        "choices": [],
        "key": "memory.auto_reflect",
        "kind": "toggle",
        "label": "Learn from each session",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": null,
        "unit": "",
        "value": "on"
      },
      {
        "about": "Reeve's icon in the desktop's tray while reeved runs (with the window installed)",
        "choices": [],
        "key": "tray.enabled",
        "kind": "toggle",
        "label": "Tray icon",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "observer",
        "step": null,
        "unit": "",
        "value": "on"
      },
      {
        "about": "reeved asks codevault every 12 hours (or Reeve, when reeved isn't running)",
        "choices": [],
        "key": "updates.check",
        "kind": "toggle",
        "label": "Check for new releases",
        "max": null,
        "min": null,
        "placeholder": "",
        "removable": false,
        "section": "updates",
        "step": null,
        "unit": "",
        "value": "on"
      }
    ],
    "note": null,
    "sections": [
      [
        "connections",
        "Connections"
      ],
      [
        "approvals",
        "Approvals"
      ],
      [
        "spend",
        "Spend"
      ],
      [
        "privacy",
        "Privacy"
      ],
      [
        "observer",
        "Observer"
      ],
      [
        "appearance",
        "Appearance"
      ],
      [
        "updates",
        "Updates"
      ]
    ]
  },
  "kind": "settings",
  "kinds": [
    [
      "openai",
      "OpenAI-compatible"
    ],
    [
      "openrouter",
      "OpenRouter"
    ],
    [
      "anthropic",
      "Anthropic"
    ],
    [
      "local",
      "local server (no key, $0)"
    ]
  ],
  "models": null,
  "observer": null,
  "privacy": {
    "background": "strict",
    "level": "standard",
    "local": false,
    "masked": [],
    "no_training": true,
    "note": null,
    "openrouter": true,
    "terms": [],
    "zdr": false
  },
  "yolo": false
};
