// Line-display cache records, the large-document frame benchmark, and
// lazy Markdown decoration state, split out of mod.rs (Phase 2
// file-size reduction; behaviour unchanged).
use super::decoration_edit::{apply_offset_delta, offset_decoration_positions};
use super::*;

/// Display info for a single buffer line.
#[derive(Clone)]
pub(crate) struct LineDisplayInfo {
    pub display_text: String,
    pub display_to_buffer: Vec<usize>,
    pub buffer_to_display: Vec<usize>,
    pub base_runs: Vec<gpui::TextRun>,
    pub font_size: f32,
    pub line_height: f32,
    pub visual_line_count: usize,
    pub wrapped_line: WrappedLine,
    pub wrap_width_px: Option<f32>,
    pub unwrapped_width_px: f32,
    pub wrap_boundary_upstream_xs: HashMap<usize, f32>,
    pub extra_height: f32,
    pub indent_px: f32,
    pub content_x: f32,
    pub horizontal_clip_right_x: Option<f32>,
    pub selection_padding_left_px: f32,
}

impl LineDisplayInfo {
    pub(crate) fn text_height(&self) -> f32 {
        if self.visual_line_count == 0 {
            0.0
        } else {
            f32::from(self.wrapped_line.size(gpui::px(self.line_height)).height)
        }
    }

    pub(crate) fn total_height(&self) -> f32 {
        self.text_height() + self.extra_height
    }
}

pub(crate) type LineDisplayCache = Vec<Option<Box<LineDisplayInfo>>>;

pub(super) const LARGE_MARKDOWN_MIN_LINES: usize = 100_000;
pub(super) const LARGE_MARKDOWN_CHUNK_LINES: usize = 128;
pub(crate) const LARGE_DOCUMENT_FRAME_BENCH_WARMUP: usize = 60;
pub(crate) const LARGE_DOCUMENT_FRAME_BENCH_SCROLL_FRAMES: usize = 240;
pub(crate) const LARGE_DOCUMENT_FRAME_BENCH_EDIT_FRAMES: usize = 120;

pub(crate) struct LargeDocumentFrameBench {
    pub(crate) output_path: PathBuf,
    pub(crate) frame: usize,
    pub(crate) last_frame: Option<Instant>,
    pub(crate) scroll_frame_intervals: Vec<Duration>,
    pub(crate) edit_frame_intervals: Vec<Duration>,
    pub(crate) frame_work_times: Vec<Duration>,
    pub(crate) pending_visible_edit_scroll: Option<(f32, f32)>,
    pub(crate) visible_edit_samples: usize,
    pub(crate) visible_edit_max_scroll_delta: f32,
    pub(crate) edit_times: Vec<Duration>,
    pub(crate) character_edit_times: Vec<Duration>,
    pub(crate) newline_edit_times: Vec<Duration>,
    pub(crate) newline_buffer_times: Vec<Duration>,
    pub(crate) newline_reparse_times: Vec<Duration>,
    pub(crate) newline_history_times: Vec<Duration>,
    pub(crate) delete_line_times: Vec<Duration>,
    pub(crate) delete_line_buffer_times: Vec<Duration>,
    pub(crate) delete_line_reparse_times: Vec<Duration>,
    pub(crate) reparse_prepare_times: Vec<Duration>,
    pub(crate) reparse_decorations_times: Vec<Duration>,
    pub(crate) reparse_outline_times: Vec<Duration>,
    pub(crate) reparse_line_display_times: Vec<Duration>,
    pub(crate) reparse_finalize_times: Vec<Duration>,
    pub(crate) selection_times: Vec<Duration>,
    pub(crate) scrollbar_jump_times: Vec<Duration>,
    pub(crate) history_times: Vec<Duration>,
    pub(crate) frame_work_started: Option<Instant>,
    pub(crate) pending_edit_offset: Option<usize>,
    pub(crate) pending_newline_offset: Option<usize>,
    pub(crate) pending_deleted_line: Option<(usize, String)>,
    pub(crate) syntax_view_samples: usize,
    pub(crate) syntax_view_misses: usize,
}

impl LargeDocumentFrameBench {
    pub(super) fn from_env() -> Option<Self> {
        std::env::var_os("MOEKA_LARGE_DOCUMENT_BENCH").map(|path| Self {
            output_path: PathBuf::from(path),
            frame: 0,
            last_frame: None,
            scroll_frame_intervals: Vec::new(),
            edit_frame_intervals: Vec::new(),
            frame_work_times: Vec::new(),
            pending_visible_edit_scroll: None,
            visible_edit_samples: 0,
            visible_edit_max_scroll_delta: 0.0,
            edit_times: Vec::new(),
            character_edit_times: Vec::new(),
            newline_edit_times: Vec::new(),
            newline_buffer_times: Vec::new(),
            newline_reparse_times: Vec::new(),
            newline_history_times: Vec::new(),
            delete_line_times: Vec::new(),
            delete_line_buffer_times: Vec::new(),
            delete_line_reparse_times: Vec::new(),
            reparse_prepare_times: Vec::new(),
            reparse_decorations_times: Vec::new(),
            reparse_outline_times: Vec::new(),
            reparse_line_display_times: Vec::new(),
            reparse_finalize_times: Vec::new(),
            selection_times: Vec::new(),
            scrollbar_jump_times: Vec::new(),
            history_times: Vec::new(),
            frame_work_started: None,
            pending_edit_offset: None,
            pending_newline_offset: None,
            pending_deleted_line: None,
            syntax_view_samples: 0,
            syntax_view_misses: 0,
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct LazyMarkdownDecorations {
    pub(super) line_count: usize,
    pub(super) parsed_chunks: Vec<bool>,
    pub(super) fenced_code_spans: Option<Vec<Range<usize>>>,
}

impl LazyMarkdownDecorations {
    pub(super) fn new(line_count: usize) -> Self {
        Self {
            line_count,
            parsed_chunks: vec![false; line_count.div_ceil(LARGE_MARKDOWN_CHUNK_LINES)],
            fenced_code_spans: None,
        }
    }

    pub(super) fn is_parsed(&self, chunk: usize) -> bool {
        self.parsed_chunks.get(chunk).copied().unwrap_or(false)
    }

    pub(super) fn mark_parsed(&mut self, chunk: usize) {
        if let Some(parsed) = self.parsed_chunks.get_mut(chunk) {
            *parsed = true;
        }
    }

    pub(super) fn invalidate_range(&mut self, range: Range<usize>) {
        if range.is_empty() || self.parsed_chunks.is_empty() {
            return;
        }
        let first = range.start / LARGE_MARKDOWN_CHUNK_LINES;
        let last = range.end.saturating_sub(1) / LARGE_MARKDOWN_CHUNK_LINES;
        for chunk in first..=last.min(self.parsed_chunks.len().saturating_sub(1)) {
            self.parsed_chunks[chunk] = false;
        }
    }

    pub(super) fn resize_after_structural_edit(
        &mut self,
        line_count: usize,
        start_line: usize,
        old_end_line_exclusive: usize,
        new_end_line_exclusive: usize,
    ) {
        self.line_count = line_count;
        let chunk_count = line_count.div_ceil(LARGE_MARKDOWN_CHUNK_LINES);
        self.parsed_chunks.resize(chunk_count, false);
        let first_invalid = start_line / LARGE_MARKDOWN_CHUNK_LINES;
        for parsed in self.parsed_chunks.iter_mut().skip(first_invalid) {
            *parsed = false;
        }

        let line_delta = new_end_line_exclusive as isize - old_end_line_exclusive as isize;
        if line_delta == 0 {
            return;
        }
        if self.fenced_code_spans.as_ref().is_some_and(|spans| {
            spans.iter().any(|span| {
                (start_line..old_end_line_exclusive).contains(&span.start)
                    || (start_line..old_end_line_exclusive).contains(&span.end.saturating_sub(1))
            })
        }) {
            self.fenced_code_spans = None;
            return;
        }
        if let Some(spans) = self.fenced_code_spans.as_mut() {
            for span in spans {
                if span.end <= start_line {
                    continue;
                }
                if span.start > start_line {
                    span.start = apply_offset_delta(span.start, line_delta);
                }
                span.end = apply_offset_delta(span.end, line_delta);
            }
        }
    }
}

pub(crate) fn new_lazy_markdown_decorations(
    line_count: usize,
) -> (Vec<LineDecoration>, LazyMarkdownDecorations) {
    let line_count = line_count.max(1);
    (
        (0..line_count).map(|_| LineDecoration::default()).collect(),
        LazyMarkdownDecorations::new(line_count),
    )
}

// Delimiter discovery only: the Markdown parser still validates the YAML mapping.
pub(crate) fn leading_front_matter_line_range(buffer: &Buffer) -> Option<Range<usize>> {
    let compact = match buffer.line_content(0).trim_start_matches('\u{feff}').trim() {
        "---" => false,
        "-" => true,
        _ => return None,
    };
    let end = (1..buffer.line_count())
        .find(|&line| {
            let source = buffer.line_content(line).trim_end();
            if compact {
                source == "-"
            } else {
                matches!(source, "---" | "...")
            }
        })
        .map_or(buffer.line_count(), |closing| closing + 1);
    Some(0..end)
}

pub(crate) fn parse_lazy_markdown_range(
    buffer: &Buffer,
    decorations: &mut Vec<LineDecoration>,
    lazy: &mut LazyMarkdownDecorations,
    range: Range<usize>,
) -> Option<Range<usize>> {
    if buffer.line_count() == 0 {
        return None;
    }

    let line_count = buffer.line_count();
    let reset = decorations.len() != line_count
        || lazy.line_count != line_count
        || lazy.parsed_chunks.len() != line_count.div_ceil(LARGE_MARKDOWN_CHUNK_LINES);
    if reset {
        eprintln!(
            "Synchronize lazy Markdown cache: buffer has {line_count} lines, decorations have {}, cache has {}",
            decorations.len(),
            lazy.line_count,
        );
        (*decorations, *lazy) = new_lazy_markdown_decorations(line_count);
    }
    let start = range.start.min(line_count.saturating_sub(1));
    let end = range.end.max(start + 1).min(line_count);
    let first_chunk = start / LARGE_MARKDOWN_CHUNK_LINES;
    let last_chunk = (end - 1) / LARGE_MARKDOWN_CHUNK_LINES;
    if (first_chunk..=last_chunk).all(|chunk| lazy.is_parsed(chunk)) {
        return None;
    }
    // Discover once per request, not once per chunk; internal blanks are not
    // parse boundaries for YAML scalars, sequences or nested mappings.
    let old_front_matter_end = decorations
        .first()
        .and_then(|decoration| decoration.table_info.as_ref())
        .filter(|table| table.is_front_matter)
        .map_or(0, |table| table.table_end_line.min(line_count));
    let front_matter_end = leading_front_matter_line_range(buffer)
        .map_or(old_front_matter_end, |span| {
            span.end.max(old_front_matter_end)
        });
    let mut changed_range = reset.then_some(0..line_count);
    if lazy.fenced_code_spans.is_none() {
        lazy.fenced_code_spans = Some(markdown::fenced_code_block_line_ranges(buffer.text()));
    }

    for chunk in first_chunk..=last_chunk {
        if lazy.is_parsed(chunk) {
            continue;
        }

        let core_start = chunk * LARGE_MARKDOWN_CHUNK_LINES;
        let core_end = ((chunk + 1) * LARGE_MARKDOWN_CHUNK_LINES).min(line_count);
        let mut parse_start = core_start;
        while parse_start > 0 && !buffer.line_content(parse_start - 1).trim().is_empty() {
            parse_start -= 1;
        }
        let mut parse_end = core_end;
        while parse_end < line_count && !buffer.line_content(parse_end).trim().is_empty() {
            parse_end += 1;
        }
        if let Some(fenced_code_spans) = lazy.fenced_code_spans.as_ref() {
            let first_candidate = fenced_code_spans.partition_point(|span| span.end <= core_start);
            for span in fenced_code_spans[first_candidate..]
                .iter()
                .take_while(|span| span.start < core_end)
            {
                parse_start = parse_start.min(span.start);
                parse_end = parse_end.max(span.end);
            }
        }

        if parse_start < front_matter_end {
            parse_start = 0;
            parse_end = parse_end.max(front_matter_end);
        }

        let byte_start = buffer.line_start(parse_start);
        let byte_end = if parse_end < line_count {
            buffer.line_start(parse_end)
        } else {
            buffer.len()
        };
        let mut parsed = if parse_start == 0 {
            markdown::parse_decorations(&buffer.text()[byte_start..byte_end])
        } else {
            markdown::parse_decorations_fragment(&buffer.text()[byte_start..byte_end])
        };
        if parse_start == 0 {
            fold::decorate_empty_front_matter(buffer, &mut parsed);
        }
        let expected_len = parse_end - parse_start;
        parsed.truncate(expected_len);
        parsed.resize_with(expected_len, LineDecoration::default);
        for decoration in &mut parsed {
            offset_decoration_positions(decoration, parse_start as isize, byte_start as isize);
        }
        decorations[parse_start..parse_end].clone_from_slice(&parsed);
        lazy.mark_parsed(chunk);
        // Whole-block expansion can fully cover other chunks. Mark them too so
        // a long frontmatter block is not reparsed for every requested chunk.
        let complete_end = if parse_end == line_count {
            line_count.div_ceil(LARGE_MARKDOWN_CHUNK_LINES)
        } else {
            parse_end / LARGE_MARKDOWN_CHUNK_LINES
        };
        for covered in parse_start.div_ceil(LARGE_MARKDOWN_CHUNK_LINES)..complete_end {
            lazy.mark_parsed(covered);
        }
        changed_range = Some(match changed_range {
            Some(changed) => changed.start.min(parse_start)..changed.end.max(parse_end),
            None => parse_start..parse_end,
        });
    }

    changed_range
}

pub(super) fn should_use_lazy_markdown_reparse(
    line_count: usize,
    force_full_reparse: bool,
) -> bool {
    line_count >= LARGE_MARKDOWN_MIN_LINES && !force_full_reparse
}
