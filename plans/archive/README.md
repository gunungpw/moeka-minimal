# Archived plans

These plans have landed on `main` and are kept for history; see the commit
for the implemented state. Living plans stay in `plans/`
(`simple-markdown-notetaking.md`, `repository-improvement-plan.md`).

| Plan | Landed in |
|---|---|
| `remove-terminal.md` | `3908f9e` Remove terminal feature, add daily notes, and prune empty panes |
| `remove-pdf-png-export.md` | `a1ec299` Remove native PDF/PNG export |
| `remove-theme-debugger.md` | `5119a39` Remove theme debugger and code-file editing |
| `remove-code-editing.md` | `5119a39` (same commit) |
| `remove-table-editor.md` | `a995c95` Migrate to official GPUI 0.3.0 and remove table editor, front-matter UI, and multi-workspace |
| `remove-front-matter-ui.md` | `a995c95` (same commit) |
| `remove-workspaces.md` | `a995c95` (same commit) |
| `remove-mermaid.md` | `baa3c4a` Remove Mermaid rendering |
| `remove-latex.md` | `4cc08d7` Remove LaTeX/MathJax rendering |
| `remove-tantivy.md` | `23f6106` Remove Tantivy and JXL, gate profiler, replace serde_yaml |
| `remove-jxl.md` | `23f6106` (same commit) |
| `profiler-feature-gate.md` | `23f6106` (same commit) |
| `replace-serde-yaml.md` | `23f6106` (same commit) |

| `extract-decoration-edit.md` | `924e15d` Extract seven subsystems into workspace crates |
| `extract-text-input.md` | `924e15d` (same commit) |
| `extract-profiler.md` | `924e15d` (same commit) |
| `extract-session.md` | `924e15d` (same commit) |
| `extract-fold-outline.md` | `924e15d` (same commit) |
| `extract-search.md` | `924e15d` (same commit) |
| `extract-file-watch.md` | `924e15d` (same commit) |
| `extract-attachments.md` | `d3d6cee` Extract attachments into moeka-attachments |
| `extract-source-edit.md` | `c75d612` Extract source_edit and code_commands cores into moeka-markdown |
| `extract-code-commands.md` | `c75d612` (same commit) |
| `extract-quick-open.md` | `f2e0861` Extract quick-open scoring into moeka-search |
| `remove-embedded-editor.md` | `e26e5db` Remove embedded_editor |

Related removals covered by other commits: PDF viewer and HTML export in
`4c7c959`; SSH workspaces and self-update in `7dcb4a1`.
