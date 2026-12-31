---
name: cgsn
description: Write notification messages (`notification.message`) for people or higher-up models through cai text-generation or direct caller payloads (`written`).
---

# cgsn: notifications

1. **Look at `works/` first.** Run `cgsn list --store .` and `cgsn find --store . <words>` to inspect similar notices and `works/<name>/notes.md`. When derived `cds` fields disagree with the person's verbatim `words`, the person's words win.
2. **Two ways to make.** Either ask `cai` (`text-generation`) through `cgsn run ... --cai <dir>`, or write the message yourself as the caller and hand it in as `written` in `brief` (no model called; same checks; caller provenance recorded).

## What `cgsn` makes

- **Kind**: `notification.message` -> `message.json` (`role: "message"`, `application/json`, no marks).
- **Two recipients**: `person` (scannable alert for the owner/operator: single-line title, plain facts, concrete `action`, no filler greetings or false failure claims on dropped links) and `model` (structured JSON `data` + concise `title`/`body`/`action` for higher-up models like `cao`).
- **Outside `cgsn`**: push/webhook delivery (`cgse` / `cgs send`), continuous docs/scripts (`cgst`), jokes (`cgsh`), reports (`cgsr`), web pages (`cgsw`).

## Brief rules

- Schema lives in `schema/notification.message.brief.json` (`cgsn schema notification.message`).
- Every brief states `topic`, `recipient` (`person` or `model`), `severity` (`info`, `warning`, `action`, or `urgent`), and `rights` (`holder`, SPDX `license`, `territories`, `audience`) — never invent rights.
- Optional fields: `channel` (topic path), `purpose`, `facts` (verbatim list), `action`, `actionUrl` (`http://` or `https://`), `tags`, `maxTitleChars`, `maxBodyChars`, `maxBodyWords`, `context`, `written`, `seed`, `alt`.
- Pass `cds` entries via `entries` (`{"brand": "...", "tone": "..."}`). Without entries, `cgsn` uses `cgsn-neutral-notice`.
- Set `"rough": true` for structural draft notices (never spends money).

## Examples (`brief` payloads)

### `person` alert (caller-written)

```json
{
  "topic": "build pipeline stopped on cgsn verify",
  "recipient": "person",
  "severity": "action",
  "channel": "ci/stuck",
  "facts": ["repo=cgsn", "job=verify"],
  "action": "Inspect the failing verify log in Forgejo",
  "written": {
    "title": "cgsn verify stopped",
    "body": "The verify job stopped on cgsn. Check the build log in Forgejo before retrying.",
    "action": "Inspect the failing verify log in Forgejo"
  },
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "owner" }
}
```

### `model` notice (model-made)

```json
{
  "topic": "Escalate repeated cai timeout to the coordinator",
  "recipient": "model",
  "severity": "warning",
  "channel": "coordinator/escalations",
  "facts": ["service=cai", "timeouts=3"],
  "action": "Hold further retries and check cai worker health",
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "coordinator" }
}
```
