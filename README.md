# cgsn: notifications

**Structured notification messages for people and higher-up models.** `cgsn` compiles briefs, `cds` brand and tone descriptions (`cgs-tone`), examples, and verbatim person words into a `cai` `text-generation` request, or accepts a caller-written message (`written` in the brief) with identical checks and provenance.

## What `cgsn` makes

| Kind | Output (`role`) | Media type | Marks |
|---|---|---|---|
| `notification.message` | `message` | `application/json` | `–` |

Every run writes `message.json` (`role: "message"`, `application/json`) containing `contract`, `recipient` (`person` or `model`), `severity` (`info`, `warning`, `action`, or `urgent`), optional `channel` and `language`, `title`, `body`, optional `action` and `actionUrl`, `tags`, `facts`, and `data`. Without a `cds` description, `cgsn` uses `cgsn-neutral-notice`.

## What `cgsn` does not make (and where its border is)

- **Dispatching push/webhook deliveries**: `cgse` / `cgs send` (events outbox) and the host's own dispatcher. `cgsn` generates the message payload only.
- **Continuous prose, docs, titles, or spoken scripts**: `cgst` (`text.passage`, `text.short`, `text.script`).
- **Jokes or playful dialogue**: `cgsh` (`humour.*`).
- **Long reports or web pages**: `cgsr` (`report.document`) and `cgsw` (`web.page`).

## Layout

| Path | Holds |
|---|---|
| [skill/README.md](skill/README.md) | How to check `works/` first, write a `notification.message` brief, or hand in `written` |
| [skill/mistakes.md](skill/mistakes.md) | Typical notification defects (critic only, never maker) |
| [uses.toml](uses.toml) | Every `cdsb` and `cdst` field followed by `cgsn` and how |
| [orders/](orders/) | Ordinary standalone orders verified by `cgs conform --generator` |
| [line/](line/) | End-to-end `cgs-line` orders, entries, and scripted model answers |
| [schema/](schema/) | JSON Schema (2020-12) for `notification.message` |
| [src/](src/) | Generator library, CLI, brief schema, prompt compiler, and quality checks |
| [works/README.md](works/README.md) | Stored works (empty in source; populated when orders run) |

## Sources

Checks and notes here cite work of others by a short path. The repositories:

| Cited as | By | Licence | Address |
|---|---|---|---|
| `fleet` | Imaginative Prompting | MIT | https://github.com/Imaginative-Prompting/fleet |
| `wegoplace` | NeedWright LLC | MIT | https://github.com/Imaginative-Prompting/wegoplace |
