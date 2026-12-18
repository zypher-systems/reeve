// Written by `REEVE_BLESS=1 cargo test -p reeve-gui keys` (src/keys.rs):
// the table the window's `keys` command returns.
const KEYS = [
  {
    "at": [
      "board"
    ],
    "id": "everywhere",
    "rows": [
      {
        "about": "open an area: needs you, health, findings, activity, spend, changed, orders, memory",
        "keys": [
          [
            "F1–F8"
          ]
        ]
      },
      {
        "about": "the board",
        "keys": [
          [
            "Ctrl",
            "B"
          ]
        ]
      },
      {
        "about": "the chat, ready to type",
        "keys": [
          [
            "Ctrl",
            "L"
          ]
        ]
      },
      {
        "about": "search everything: fixes, findings, orders, memory, receipts",
        "keys": [
          [
            "Ctrl",
            "K"
          ]
        ]
      },
      {
        "about": "a fresh session: the chat clears, the board stays",
        "keys": [
          [
            "Ctrl",
            "N"
          ]
        ]
      },
      {
        "about": "settings",
        "keys": [
          [
            "Ctrl",
            ","
          ]
        ]
      },
      {
        "about": "close a menu or this sheet; in the message box, stop Reeve",
        "keys": [
          [
            "Esc"
          ]
        ]
      },
      {
        "about": "this sheet (outside a text box)",
        "keys": [
          [
            "?"
          ]
        ]
      }
    ],
    "title": "Everywhere"
  },
  {
    "at": [
      "chat"
    ],
    "id": "message",
    "rows": [
      {
        "about": "send",
        "keys": [
          [
            "Enter"
          ]
        ]
      },
      {
        "about": "a new line",
        "keys": [
          [
            "Shift",
            "Enter"
          ],
          [
            "Alt",
            "Enter"
          ]
        ]
      },
      {
        "about": "a command: see Commands below",
        "keys": [
          [
            "/"
          ]
        ]
      }
    ],
    "title": "The message box"
  },
  {
    "at": [],
    "id": "approval",
    "rows": [
      {
        "about": "select the card (or click it): these keys then answer it",
        "keys": [
          [
            "Tab"
          ]
        ]
      },
      {
        "about": "yes",
        "keys": [
          [
            "y"
          ]
        ]
      },
      {
        "about": "yes to the rest of this request (or this change)",
        "keys": [
          [
            "a"
          ]
        ]
      },
      {
        "about": "this kind of change, all session",
        "keys": [
          [
            "s"
          ]
        ]
      },
      {
        "about": "no",
        "keys": [
          [
            "n"
          ],
          [
            "Esc"
          ]
        ]
      },
      {
        "about": "in the reason box: deny, with the reason",
        "keys": [
          [
            "Enter"
          ]
        ]
      },
      {
        "about": "in the box under a floor step, with yes typed: approve",
        "keys": [
          [
            "Enter"
          ]
        ]
      }
    ],
    "title": "An approval"
  },
  {
    "at": [],
    "id": "pager",
    "rows": [
      {
        "about": "back to the card, or close (nothing is answered)",
        "keys": [
          [
            "Esc"
          ]
        ]
      },
      {
        "about": "in the find box: the next, the last match",
        "keys": [
          [
            "Enter"
          ],
          [
            "Shift",
            "Enter"
          ]
        ]
      }
    ],
    "title": "The pager (See all rows, Show full output)"
  },
  {
    "at": [],
    "id": "search",
    "rows": [
      {
        "about": "move through what's found",
        "keys": [
          [
            "↓"
          ],
          [
            "↑"
          ]
        ]
      },
      {
        "about": "open it",
        "keys": [
          [
            "Enter"
          ]
        ]
      },
      {
        "about": "close",
        "keys": [
          [
            "Esc"
          ]
        ]
      }
    ],
    "title": "Search everything (ctrl+k)"
  },
  {
    "at": [
      "settings"
    ],
    "id": "key",
    "rows": [
      {
        "about": "in Settings, a connection's key box: save the key",
        "keys": [
          [
            "Enter"
          ]
        ]
      }
    ],
    "title": "An API key or sudo's password"
  },
  {
    "at": [],
    "id": "help",
    "rows": [
      {
        "about": "close",
        "keys": [
          [
            "Esc"
          ],
          [
            "?"
          ]
        ]
      }
    ],
    "title": "This help"
  },
  {
    "at": [],
    "id": "commands",
    "rows": [
      {
        "about": "connections and API keys",
        "keys": [
          [
            "/providers"
          ]
        ]
      },
      {
        "about": "choose the model (live prices)",
        "keys": [
          [
            "/model"
          ]
        ]
      },
      {
        "about": "standing orders: what Reeve may do unattended",
        "keys": [
          [
            "/orders"
          ]
        ]
      },
      {
        "about": "what the observer noticed; drafted fixes",
        "keys": [
          [
            "/findings"
          ]
        ]
      },
      {
        "about": "the reeved service and the drafter's budget",
        "keys": [
          [
            "/observer"
          ]
        ]
      },
      {
        "about": "what it cost: day, week, month, by session and role",
        "keys": [
          [
            "/spend"
          ]
        ]
      },
      {
        "about": "vitals over time, disks, what changed",
        "keys": [
          [
            "/system"
          ]
        ]
      },
      {
        "about": "the state of the machine as a page: charts, drift, findings",
        "keys": [
          [
            "/report"
          ]
        ]
      },
      {
        "about": "is a newer Reeve out, and how to get it",
        "keys": [
          [
            "/update"
          ]
        ]
      },
      {
        "about": "what the model sees; OpenRouter routing",
        "keys": [
          [
            "/privacy"
          ]
        ]
      },
      {
        "about": "spend caps, approvals, notifications, thresholds, appearance, updates",
        "keys": [
          [
            "/settings"
          ]
        ]
      },
      {
        "about": "/settings on Appearance: theme (previewed as you pick), mouse, animation",
        "keys": [
          [
            "/appearance"
          ]
        ]
      },
      {
        "about": "what Reeve knows: facts, runbooks, preferences",
        "keys": [
          [
            "/memory"
          ]
        ]
      },
      {
        "about": "learn from this session now",
        "keys": [
          [
            "/reflect"
          ]
        ]
      },
      {
        "about": "everything Reeve did; undo and verify",
        "keys": [
          [
            "/receipts"
          ]
        ]
      },
      {
        "about": "start a fresh session: clear the chat, keep everything else (ctrl+n)",
        "keys": [
          [
            "/new"
          ]
        ]
      },
      {
        "about": "toggle auto-approve (the floor still asks)",
        "keys": [
          [
            "/yolo"
          ]
        ]
      },
      {
        "about": "keys and commands",
        "keys": [
          [
            "/help"
          ]
        ]
      },
      {
        "about": "leave Reeve",
        "keys": [
          [
            "/quit"
          ]
        ]
      }
    ],
    "title": "Commands (type them in the message box)"
  }
];
