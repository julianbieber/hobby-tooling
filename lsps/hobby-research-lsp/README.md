# hobby-research-lsp

| Field        | Value                                       |
| ------------ | ------------------------------------------- |
| Type         | language server (Rust)                      |
| Owner        | @julianbieber                               |
| Dependencies | `tower-lsp`, the `hresearch` lib            |
| Status       | v2 — goto-definition on links and refs; workspace symbols over every card |

Serves `.hresearch` files (see `skills/research/README.md`). First capability:
`gd` on a URL opens that URL in the browser, and `gd` on a `[k]` ref opens
source `[k]`'s URL.

Source `[k]` is the line that starts with `[k] <url>` — after the `source` label
on a card, flush left under a matrix or figure. `[unsourced]`,
and a ref the file lists no source for, open nothing.

A link is the same token `tree-sitter-hresearch` colours — from `http://` or
`https://` to the next whitespace — so the `#L42-L49` anchor on a snippet link is
kept.

The server first asks the editor to open it (`window/showDocument` with
`external: true`); when the editor declines, it runs `$BROWSER <url>`, falling
back to `xdg-open`. The same route `hobby-mml-lsp` takes for a dependency's
docs. Goto-definition itself returns nothing, so the cursor stays put.

Second capability, `workspace/symbol` (`space S` in Helix): it asks the
`hresearch` lib's index for the workspace root and returns the cards of
every project as three kinds of symbol — the question (`File`), each identifier
the card cites (`Struct`, `Enum`, `Interface`, `Function` or `Constant`, by the
docs.rs item URL that names it) and the `crate@version` (`Package`). The
container reads `<project>/<task> <crate>@<version> <tag>`, so the tag shows
beside a match. Helix does not filter the name column, so the filtering is
the index's: a case-insensitive substring per query word. A card retracted with `hresearch retract` is not listed. An index
that cannot be opened, or a query over five seconds, answers empty. The Helix fork's `languages.toml`
attaches the server to `rust` and `markdown` with
`only-features = ["workspace-symbols"]`.

No diagnostics: `hresearch check` is what validates a research file.

## Install

```
just install-research   # cargo install hobby-research-lsp
```
