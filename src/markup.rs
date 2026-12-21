//! WhatsApp message markup for egui.
//!
//! `*bold*`, `_italic_`, `~struck~`, `` `mono` ``, fenced blocks, `> `
//! quotes, `* ` lists, links, phone numbers, email addresses, and named
//! `@mentions`. Emoji go through [`crate::emoji`].

use std::cell::Cell;
use std::ops::Range;
use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{Color32, FontId, Galley, Pos2, Stroke, TextFormat};
use fastframe_text::snap_to_pixels;

use crate::bidi;
use crate::emoji;
use crate::theme;

/// WhatsApp mention id and display name.
#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    pub user: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub size: f32,
    pub color: Color32,
    pub secondary: Color32,
    pub link: Color32,
    pub mention: Color32,
}

/// Message text prepared for painting.
pub struct Text {
    pub galley: Arc<Galley>,
    placements: Vec<String>,
    /// Character ranges linked to web addresses.
    pub links: Vec<(Range<usize>, String)>,
    /// Whether the message is emoji-only and should use a larger size.
    pub big: bool,
    accessible_text: String,
}

impl Text {
    /// Search the displayed text, mapping expanded emoji and Unicode case
    /// folds back to the galley's logical character positions.
    pub fn search_ranges(&self, query: &str) -> Vec<Range<usize>> {
        let query: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
        if query.is_empty() {
            return Vec::new();
        }
        let mut characters = Vec::new();
        let mut positions = Vec::new();
        let mut emoji = self.placements.iter();
        for (index, character) in self.galley.text().chars().enumerate() {
            let replacement = (character == crate::emoji::PLACEHOLDER)
                .then(|| emoji.next())
                .flatten();
            if let Some(replacement) = replacement {
                for folded in replacement.chars().flat_map(char::to_lowercase) {
                    characters.push(folded);
                    positions.push(index);
                }
            } else {
                for folded in character.to_lowercase() {
                    characters.push(folded);
                    positions.push(index);
                }
            }
        }
        characters
            .windows(query.len())
            .enumerate()
            .filter(|(_, window)| *window == query.as_slice())
            .map(|(index, _)| positions[index]..positions[index + query.len() - 1] + 1)
            .collect()
    }

    pub fn paint_search_matches(&self, ui: &egui::Ui, pos: Pos2, query: &str, color: Color32) {
        for range in self.search_ranges(query) {
            for (_, bounds) in bidi::char_bounds_by_row(&self.galley, range.start, range.end) {
                ui.painter()
                    .rect_filled(bounds.translate(pos.to_vec2()).expand(1.0), 2.0, color);
            }
        }
    }

    /// Emoji sequences represented by placeholder glyphs.
    pub fn placements(&self) -> &[String] {
        &self.placements
    }

    /// Returns the link at a character index.
    pub fn link_at(&self, character: usize) -> Option<&str> {
        self.links
            .iter()
            .find(|(range, _)| range.contains(&character))
            .map(|(_, url)| url.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    mono: bool,
    link: Option<String>,
    mention: bool,
    /// Paints a quoted line's bar and indent.
    quote: bool,
}

/// Lays text out within `max_width`.
pub fn layout(
    ui: &egui::Ui,
    text: &str,
    mentions: &[Mention],
    style: &Style,
    max_width: f32,
) -> Text {
    let prepared = prepared(ui, text, mentions, style);
    let mut job = prepared.job.clone();
    job.wrap.max_width = max_width;
    // egui keeps the galley for a job it laid out last frame, and lays it out
    // again when its fonts change, so only the parse above is cached here.
    let galley = bidi::layout_job(ui, job);
    Text {
        galley,
        placements: prepared.placements.clone(),
        links: prepared.links.clone(),
        big: prepared.big,
        accessible_text: prepared.accessible_text.clone(),
    }
}

/// A message's text parsed into styled runs, before it is wrapped to a width.
struct Prepared {
    job: LayoutJob,
    placements: Vec<String>,
    links: Vec<(Range<usize>, String)>,
    big: bool,
    accessible_text: String,
}

/// Parsed texts kept between frames. Scrolling a chat of long messages spent
/// a third of each frame parsing markup, links and emoji it had parsed the
/// frame before.
#[derive(Default)]
struct Cache {
    entries: std::collections::HashMap<u64, (Arc<Prepared>, u64)>,
}

/// Parsed texts kept before the ones not drawn in the last two frames go.
const CACHE_ENTRIES: usize = 2048;

fn cache(ctx: &egui::Context) -> Arc<std::sync::Mutex<Cache>> {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Arc<std::sync::Mutex<Cache>>>(egui::Id::new(
            "zapfast-markup-cache",
        ))
        .clone()
    })
}

/// Drops every parsed text: the emoji placeholders were measured with the
/// fonts in place when they were parsed.
pub fn fonts_changed(ctx: &egui::Context) {
    cache(ctx)
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .entries
        .clear();
}

/// What a parse depends on: everything but the width it is wrapped to.
fn cache_key(ui: &egui::Ui, text: &str, mentions: &[Mention], style: &Style) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    for mention in mentions {
        mention.user.hash(&mut hasher);
        mention.name.hash(&mut hasher);
    }
    mentions.len().hash(&mut hasher);
    style.size.to_bits().hash(&mut hasher);
    theme::regular(style.size).size.to_bits().hash(&mut hasher);
    for color in [style.color, style.secondary, style.link, style.mention] {
        color.to_array().hash(&mut hasher);
    }
    ui.pixels_per_point().to_bits().hash(&mut hasher);
    hasher.finish()
}

fn prepared(ui: &egui::Ui, text: &str, mentions: &[Mention], style: &Style) -> Arc<Prepared> {
    let key = cache_key(ui, text, mentions, style);
    let frame = ui.ctx().cumulative_frame_nr();
    let cache = cache(ui.ctx());
    if let Some((prepared, used)) = cache
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .entries
        .get_mut(&key)
    {
        *used = frame;
        return Arc::clone(prepared);
    }
    let prepared = Arc::new(prepare(ui, text, mentions, style));
    let mut cache = cache.lock().unwrap_or_else(|poison| poison.into_inner());
    if cache.entries.len() >= CACHE_ENTRIES {
        cache
            .entries
            .retain(|_, (_, used)| used.saturating_add(1) >= frame);
    }
    cache.entries.insert(key, (Arc::clone(&prepared), frame));
    prepared
}

fn prepare(ui: &egui::Ui, text: &str, mentions: &[Mention], style: &Style) -> Prepared {
    let big = emoji::only_emoji(text).is_some_and(|count| count <= 3);
    let size = if big { style.size * 2.4 } else { style.size };
    let mut job = LayoutJob::default();
    let mut placements = Vec::new();
    let mut links = Vec::new();
    let mut characters = 0;
    for span in parse(text, mentions) {
        let font_id = if span.mono {
            FontId::monospace(size * 0.95)
        } else if span.bold || span.mention {
            theme::bold(size)
        } else {
            theme::regular(size)
        };
        let color = if span.link.is_some() {
            style.link
        } else if span.mention {
            style.mention
        } else if span.quote && span.text.starts_with('▎') {
            style.secondary
        } else {
            style.color
        };
        let format = TextFormat {
            font_id,
            color,
            italics: span.italic,
            underline: if span.link.is_some() {
                Stroke::new(1.0, style.link)
            } else {
                Stroke::NONE
            },
            strikethrough: if span.strike {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        };
        let before = characters;
        let after = before + emoji::append(ui, &mut job, &mut placements, &span.text, &format);
        if let Some(url) = span.link {
            links.push((before..after, url));
        }
        characters = after;
    }
    if job.text.is_empty() {
        job.append(
            " ",
            0.0,
            TextFormat::simple(theme::regular(size), style.color),
        );
    }
    Prepared {
        job,
        placements,
        links,
        big,
        accessible_text: plain(text, mentions),
    }
}

/// Paints laid-out text at `pos`.
pub fn paint(ui: &egui::Ui, text: &Text, pos: Pos2, fallback: Color32) {
    ui.painter().galley(pos, text.galley.clone(), fallback);
    emoji::paint(ui, &text.galley, pos, &text.placements);
}

/// Paints selectable text. The response must sense clicks and drags. Set
/// `visible` false for off-screen galleys kept only for selection state.
pub fn paint_selectable(
    ui: &egui::Ui,
    text: &Text,
    response: &egui::Response,
    pos: Pos2,
    fallback: Color32,
    visible: bool,
) {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Label,
            ui.is_enabled(),
            &text.accessible_text,
        )
    });
    // Touch pans the enclosing scroll area. egui's label-selection plugin
    // starts selecting from a primary pointer press, even before a drag is
    // decided, so click-only senses alone cannot keep touch scrolling clean.
    if ui.input(|input| {
        input.any_touches()
            || input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Touch { .. }))
    }) {
        if visible {
            paint(ui, text, pos, fallback);
        }
        return;
    }
    // egui treats non-overlapping text bounds as separate columns. Incoming
    // and outgoing bubbles are one transcript even when both contain short
    // text. Give selection a shared column while keeping every glyph in its
    // original screen position; layout, hit targets, and link offsets stay put.
    let mut galley = (*text.galley).clone();
    let column = ui.clip_rect().x_range();
    // Both ends on whole physical pixels: egui rounds where it paints the
    // galley, not this shift, so a fractional offset left every glyph of a
    // bubble between pixels and blurred it (0.21 px at 133%).
    let ppp = ui.pixels_per_point();
    let pos = Pos2::new(snap_to_pixels(pos.x, ppp), pos.y);
    let offset = pos.x - snap_to_pixels(column.min, ppp);
    for row in &mut galley.rows {
        row.pos.x += offset;
    }
    galley.rect.min.x = 0.0;
    galley.rect.max.x = column.span();
    galley.mesh_bounds = galley.mesh_bounds.translate(egui::vec2(offset, 0.0));
    let selection_pos = Pos2::new(snap_to_pixels(column.min, ppp), pos.y);
    let draw = || {
        egui::text_selection::LabelSelectionState::label_text_selection(
            ui,
            response,
            selection_pos,
            Arc::new(galley),
            fallback,
            egui::Stroke::NONE,
        );
    };
    #[cfg(target_os = "linux")]
    crate::primary_selection::with_label_copy(ui.ctx(), draw);
    #[cfg(not(target_os = "linux"))]
    draw();
    if visible {
        emoji::paint(ui, &text.galley, pos, &text.placements);
    }
}

/// The web addresses in `text`, each once, in reading order, found the way
/// a bubble underlines them. Mail addresses are left out: they do not open
/// in a browser.
pub fn links(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for span in parse(text, &[]) {
        if let Some(link) = span.link
            && !link.starts_with("mailto:")
            && !found.contains(&link)
        {
            found.push(link);
        }
    }
    found
}

/// Plain text with resolved mentions, used in previews.
pub fn plain(text: &str, mentions: &[Mention]) -> String {
    parse(text, mentions)
        .into_iter()
        .map(|span| span.text)
        .collect()
}

/// Replaces mention ids with names without parsing other markup.
pub fn name_mentions(text: &str, mentions: &[Mention]) -> String {
    if mentions.is_empty() {
        return text.to_owned();
    }
    plain(text, mentions)
}

fn parse(text: &str, mentions: &[Mention]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut in_block = false;
    let mut first = true;
    for line in text.split('\n') {
        if !first {
            spans.push(Span {
                text: "\n".to_owned(),
                ..Default::default()
            });
        }
        first = false;
        let trimmed = line.trim_end();
        // A standalone ``` toggles a block. Inline ``` is handled below.
        if trimmed.trim() == "```" {
            in_block = !in_block;
            continue;
        }
        if in_block {
            spans.push(Span {
                text: line.to_owned(),
                mono: true,
                ..Default::default()
            });
            continue;
        }
        let mut quote = false;
        let mut content = line;
        if let Some(rest) = content.strip_prefix("> ") {
            quote = true;
            content = rest;
            spans.push(Span {
                text: "▎ ".to_owned(),
                quote: true,
                ..Default::default()
            });
        }
        let indent = content.len() - content.trim_start().len();
        let body = &content[indent..];
        let bullet = ["* ", "- ", "• ", "◦ "]
            .into_iter()
            .find_map(|marker| body.strip_prefix(marker));
        if let Some(rest) = bullet {
            spans.push(Span {
                text: format!("{}•  ", &content[..indent]),
                quote,
                ..Default::default()
            });
            content = rest;
        }
        for mut span in inline(content) {
            span.quote = quote;
            if span.mono {
                spans.push(span);
            } else {
                spans.extend(link_and_mention(span, mentions));
            }
        }
    }
    spans
}

/// Inline markers within one line.
fn inline(line: &str) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let byte_offsets: Vec<usize> = line.char_indices().map(|(offset, _)| offset).collect();
    let index = LineIndex::build(line, &chars, &byte_offsets);
    let mut spans = Vec::new();
    let mut run = String::new();
    // bold, italic, strike
    let mut flags = [false; 3];
    // Once a marker fails to find a closer with no other markers open, no later
    // opener of that marker with no other markers open can close either.
    let mut no_closer = [false; 3];
    let flush = |run: &mut String, spans: &mut Vec<Span>, flags: [bool; 3]| {
        if !run.is_empty() {
            spans.push(Span {
                text: std::mem::take(run),
                bold: flags[0],
                italic: flags[1],
                strike: flags[2],
                ..Default::default()
            });
        }
    };
    let mut i = 0;
    while i < chars.len() {
        if let Some((start, end, after)) = index.mono[i] {
            flush(&mut run, &mut spans, flags);
            spans.push(Span {
                text: chars[start..end].iter().collect(),
                mono: true,
                ..Default::default()
            });
            i = after;
            continue;
        }
        // Keep formatting characters inside URLs and email addresses literal.
        if let Some(end) = index.link_end_at(line, &byte_offsets, i, flags) {
            run.extend(&chars[i..end]);
            i = end;
            continue;
        }
        let c = chars[i];
        if let Some(marker_idx) = marker_index(c) {
            if flags[marker_idx] {
                if is_closer(&chars, i) {
                    flush(&mut run, &mut spans, flags);
                    flags[marker_idx] = false;
                    i += 1;
                    continue;
                }
            } else if is_opener(&chars, i) && !(flags == [false; 3] && no_closer[marker_idx]) {
                let mut candidate = flags;
                candidate[marker_idx] = true;
                if has_closer(line, &chars, &byte_offsets, &index, i + 1, c, candidate) {
                    flush(&mut run, &mut spans, flags);
                    flags[marker_idx] = true;
                    i += 1;
                    continue;
                } else if flags == [false; 3] {
                    no_closer[marker_idx] = true;
                }
            }
        }
        run.push(c);
        i += 1;
    }
    flush(&mut run, &mut spans, flags);
    spans
}

fn marker_index(c: char) -> Option<usize> {
    match c {
        '*' => Some(0),
        '_' => Some(1),
        '~' => Some(2),
        _ => None,
    }
}

fn is_triple_backtick(chars: &[char], at: usize) -> bool {
    at + 2 < chars.len() && chars[at] == '`' && chars[at + 1] == '`' && chars[at + 2] == '`'
}

/// How many times looking for markers and addresses may read through a line,
/// plus a floor that lines of a few hundred characters never reach.
const SCAN_PASSES: usize = 64;
const SCAN_FLOOR: usize = 64 * 1024;

/// What looking for markers and addresses may still read on one line (or,
/// for addresses, one span). Ordinary text stays far below it. Without it a
/// crafted line of markers opened inside another (`_x *a *a … x_`) or of
/// address fragments (`a.a.a…`, `a@a@a…`) was read again from each of its
/// characters, every frame it was drawn: seconds per frame at WhatsApp's
/// 65,536 characters. Once it is spent, the rest of the line's markers and
/// addresses are left as typed.
struct Budget(Cell<usize>);

impl Budget {
    fn for_len(len: usize) -> Self {
        Self(Cell::new(
            len.saturating_mul(SCAN_PASSES).saturating_add(SCAN_FLOOR),
        ))
    }

    /// Takes `cost` from what is left, and says whether anything was left.
    fn spend(&self, cost: usize) -> bool {
        let left = self.0.get();
        self.0.set(left.saturating_sub(cost));
        left > 0
    }
}

/// Precomputed inline monospace and link candidates for one line so `inline()`
/// and `has_closer()` stay linear even with many unmatched markers.
struct LineIndex {
    mono: Vec<Option<(usize, usize, usize)>>,
    link_raw_end: Vec<usize>,
    /// Shared by the link scan here and `has_closer()`.
    budget: Budget,
}

impl LineIndex {
    fn build(line: &str, chars: &[char], byte_offsets: &[usize]) -> Self {
        let len = chars.len();
        let budget = Budget::for_len(line.len());
        let mut mono = vec![None; len];
        let mut no_triple_close = false;
        let mut no_single_close = false;
        let mut i = 0;
        while i < len {
            if !no_triple_close && is_triple_backtick(chars, i) {
                match (i + 3..len).find(|&at| is_triple_backtick(chars, at)) {
                    Some(close) if close > i + 3 => {
                        mono[i] = Some((i + 3, close, close + 3));
                        i = close + 3;
                        continue;
                    }
                    None => no_triple_close = true,
                    Some(_) => {}
                }
            }
            if !no_single_close && chars[i] == '`' {
                match chars[i + 1..].iter().position(|c| *c == '`') {
                    Some(offset) => {
                        let close = i + 1 + offset;
                        if close > i + 1 {
                            mono[i] = Some((i + 1, close, close + 1));
                            i = close + 1;
                            continue;
                        }
                    }
                    None => no_single_close = true,
                }
            }
            i += 1;
        }

        let mut next_delim = vec![line.len(); len];
        let mut next_mono = vec![line.len(); len];
        let mut next_bracket_or_delim = vec![line.len(); len];
        let mut next_non_host = vec![line.len(); len];
        let mut next_slash = vec![usize::MAX; len];
        let mut next_at = vec![usize::MAX; len];
        let mut next_dot = vec![usize::MAX; len];
        let mut delim = line.len();
        let mut mono_at = line.len();
        let mut bracket_or_delim = line.len();
        let mut non_host = line.len();
        let mut slash = usize::MAX;
        let mut at = usize::MAX;
        let mut dot = usize::MAX;
        for idx in (0..len).rev() {
            let c = chars[idx];
            let byte = byte_offsets[idx];
            if mono[idx].is_some() {
                mono_at = byte;
            }
            if is_link_delimiter(c) {
                delim = byte;
                bracket_or_delim = byte;
                non_host = byte;
                slash = usize::MAX;
                at = usize::MAX;
                dot = usize::MAX;
            } else {
                if matches!(c, '(' | ')' | '[' | ']') {
                    bracket_or_delim = byte;
                }
                if !(c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':')) {
                    non_host = byte;
                }
                if c == '/' {
                    slash = byte;
                } else if c == '@' {
                    at = byte;
                } else if c == '.' {
                    dot = byte;
                }
            }
            next_delim[idx] = delim;
            next_mono[idx] = mono_at;
            next_bracket_or_delim[idx] = bracket_or_delim;
            next_non_host[idx] = non_host;
            next_slash[idx] = slash;
            next_at[idx] = at;
            next_dot[idx] = dot;
        }

        let mut link_raw_end = vec![0usize; len];
        let mut i = 0;
        while i < len {
            if let Some((_, _, after)) = mono[i] {
                i = after;
                continue;
            }
            let at_boundary = i == 0 || !chars[i - 1].is_alphanumeric();
            if at_boundary && chars[i].is_ascii_alphanumeric() {
                let start_byte = byte_offsets[i];
                let limit_byte = next_delim[i].min(next_mono[i]);
                if !budget.spend(limit_byte - start_byte) {
                    break;
                }
                let chunk = &line[start_byte..limit_byte];
                let maybe_scheme = starts_with_link_scheme(chunk);
                let email_limit = next_bracket_or_delim[i].min(limit_byte);
                let maybe_email = next_at[i] < email_limit
                    && next_at[i] > start_byte
                    && next_slash[i] >= email_limit;
                let maybe_domain = if !maybe_scheme && !maybe_email {
                    let host_limit = next_non_host[i].min(limit_byte);
                    next_dot[i] < host_limit && {
                        let mut host = &line[start_byte..host_limit];
                        while let Some(stripped) = strip_trailing_link_punct(host, [true; 3]) {
                            host = stripped;
                        }
                        is_domain(host)
                    }
                } else {
                    false
                };
                if maybe_scheme || maybe_email || maybe_domain {
                    let raw_end_byte = link_token_end(&line[..next_mono[i]], start_byte);
                    if let Some((trimmed_end_byte, _)) =
                        classify_link_token(line, start_byte, raw_end_byte, [true; 3])
                    {
                        let raw_end_char = byte_offsets.binary_search(&raw_end_byte).unwrap_or(len);
                        let min_end_char =
                            byte_offsets.binary_search(&trimmed_end_byte).unwrap_or(len);
                        link_raw_end[i] = raw_end_char;
                        i = min_end_char.max(i + 1);
                        continue;
                    }
                }
            }
            i += 1;
        }

        Self {
            mono,
            link_raw_end,
            budget,
        }
    }

    fn link_end_at(
        &self,
        line: &str,
        byte_offsets: &[usize],
        i: usize,
        open_markers: [bool; 3],
    ) -> Option<usize> {
        let raw_end_char = self.link_raw_end[i];
        if raw_end_char == 0 {
            return None;
        }
        let start_byte = byte_offsets[i];
        let raw_end_byte = byte_offsets
            .get(raw_end_char)
            .copied()
            .unwrap_or(line.len());
        let (trimmed_end_byte, _) =
            classify_link_token(line, start_byte, raw_end_byte, open_markers)?;
        Some(
            byte_offsets
                .binary_search(&trimmed_end_byte)
                .unwrap_or(byte_offsets.len()),
        )
    }
}

fn is_opener(chars: &[char], i: usize) -> bool {
    let before_ok = i == 0 || !chars[i - 1].is_alphanumeric();
    let after_ok = chars
        .get(i + 1)
        .is_some_and(|next| !next.is_whitespace() && *next != chars[i]);
    before_ok && after_ok
}

fn is_closer(chars: &[char], i: usize) -> bool {
    let before_ok = i > 0 && !chars[i - 1].is_whitespace() && chars[i - 1] != chars[i];
    let after_ok = chars.get(i + 1).is_none_or(|next| !next.is_alphanumeric());
    before_ok && after_ok
}

fn has_closer(
    line: &str,
    chars: &[char],
    byte_offsets: &[usize],
    index: &LineIndex,
    from: usize,
    marker: char,
    mut open_markers: [bool; 3],
) -> bool {
    let mut j = from;
    while j < chars.len() {
        // Once the line's budget is spent, the marker stays literal.
        if !index.budget.spend(1) {
            return false;
        }
        if let Some((_, _, after)) = index.mono[j] {
            j = after;
            continue;
        }
        if let Some(end) = index.link_end_at(line, byte_offsets, j, open_markers) {
            // Trimming the address read it through.
            index.budget.spend(end.saturating_sub(j));
            j = end;
            continue;
        }
        if chars[j] == marker && is_closer(chars, j) {
            return true;
        }
        if let Some(other) = marker_index(chars[j])
            && open_markers[other]
            && is_closer(chars, j)
        {
            open_markers[other] = false;
        }
        j += 1;
    }
    false
}

/// Splits a plain span around web addresses and mentions.
fn link_and_mention(span: Span, mentions: &[Mention]) -> Vec<Span> {
    let mut out = Vec::new();
    let text = span.text.as_str();
    let mut plain_start = 0;
    let mut i = 0;
    let bytes = text.as_bytes();
    // A run of brackets, spaces and hyphens with no digit holds no phone
    // number from any start inside it; scanning it again from each start made
    // a line of `(((...` quadratic.
    let mut no_phone_until = 0;
    let budget = Budget::for_len(text.len());
    while i < text.len() {
        if !text.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let at_boundary = i == 0
            || !text[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric());
        if at_boundary {
            let phone = if i >= no_phone_until
                && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'+' | b'('))
            {
                let found = phone_at(text, i);
                if found.is_none() {
                    no_phone_until = phone_run_end(text, i);
                }
                found
            } else {
                None
            };
            if let Some((end, digits, valid)) = phone {
                if valid {
                    push_plain(&mut out, &span, &text[plain_start..i]);
                    out.push(Span {
                        text: text[i..end].to_owned(),
                        link: Some(format!("tel:{digits}")),
                        bold: span.bold,
                        italic: span.italic,
                        strike: span.strike,
                        quote: span.quote,
                        ..Default::default()
                    });
                    plain_start = end;
                    i = end;
                    continue;
                }
                if digits.is_empty() && end > i {
                    i = end;
                    continue;
                }
                // A number's run is probed once (#1246): any later digit inside
                // it ends at the same character with fewer digits or the same
                // rejecting suffix. Do not step `i` past an oversized number
                // ending in `@`, so the email parser still inspects it.
                no_phone_until = end.max(no_phone_until);
                if digits.len() > 15 && !text[end..].starts_with('@') {
                    i = end;
                    continue;
                }
            }
            if bytes[i] == b'@'
                && let Some((end, mention)) = mention_at(text, i, mentions)
            {
                push_plain(&mut out, &span, &text[plain_start..i]);
                out.push(Span {
                    text: format!("@{}", mention.name),
                    mention: true,
                    quote: span.quote,
                    ..Default::default()
                });
                plain_start = end;
                i = end;
                continue;
            }
            // Links start with a letter or digit. Skip punctuation runs.
            if bytes[i].is_ascii_alphanumeric()
                && let Some((end, url)) = link_at(text, i, &budget)
            {
                push_plain(&mut out, &span, &text[plain_start..i]);
                out.push(Span {
                    text: text[i..end].to_owned(),
                    link: Some(url),
                    bold: span.bold,
                    italic: span.italic,
                    strike: span.strike,
                    quote: span.quote,
                    ..Default::default()
                });
                plain_start = end;
                i = end;
                continue;
            }
        }
        i += 1;
    }
    push_plain(&mut out, &span, &text[plain_start..]);
    out
}

/// Where the run of phone characters (digits, `+` first, spaces, hyphens and
/// brackets) that starts at `at` ends.
fn phone_run_end(text: &str, at: usize) -> usize {
    let mut end = at;
    for (offset, c) in text[at..].char_indices() {
        let part =
            c.is_ascii_digit() || matches!(c, ' ' | '-' | '(' | ')') || (c == '+' && offset == 0);
        if !part {
            break;
        }
        end = at + offset + c.len_utf8();
    }
    end
}

/// Finds a phone candidate with optional spaces, hyphens, and parentheses.
/// Dots are excluded so formatted tax IDs such as XXX.XXX.XXX-XX stay plain.
/// The validity flag lets the caller skip an oversized number as one token.
fn phone_at(text: &str, at: usize) -> Option<(usize, String, bool)> {
    // Reject an ISO date before scanning through the space after it; the next
    // token may be a time or a separate phone number.
    let date_at = at + usize::from(text[at..].starts_with('('));
    let iso_date = text
        .as_bytes()
        .get(date_at..date_at + 10)
        .is_some_and(|date| {
            date[4] == b'-'
                && date[7] == b'-'
                && date[..4].iter().all(u8::is_ascii_digit)
                && date[5..7].iter().all(u8::is_ascii_digit)
                && date[8..].iter().all(u8::is_ascii_digit)
        });
    if iso_date {
        return Some((date_at + 10, String::new(), false));
    }

    let mut end = at;
    let mut digits = String::new();
    for (offset, c) in text[at..].char_indices() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if matches!(c, '+' | ' ' | '-' | '(' | ')') {
            if c == '+' && offset != 0 {
                break;
            }
        } else {
            break;
        }
        end = at + offset + c.len_utf8();
    }
    while end > at && text[..end].ends_with([' ', '-', '(']) {
        end -= text[..end].chars().next_back()?.len_utf8();
    }
    let following = text[end..].chars().next();
    let valid = digits.len() >= 7
        && digits.len() <= 15
        && following.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '@');
    (!digits.is_empty()).then_some((
        end,
        if text[at..].starts_with('+') {
            format!("+{digits}")
        } else {
            digits
        },
        valid,
    ))
}

fn push_plain(out: &mut Vec<Span>, template: &Span, text: &str) {
    if !text.is_empty() {
        out.push(Span {
            text: text.to_owned(),
            link: None,
            mention: false,
            ..template.clone()
        });
    }
}

fn boundary_before(text: &str, at: usize) -> bool {
    text[..at]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric() && c != '_')
}

/// Writes each `@<user>` token that names one of `names` (`user`, name) as
/// `@<name>`, for a forward, which carries no mentions: WhatsApp sends it
/// without them so nobody is tagged again, and the bare token would read as a
/// number or privacy id.
pub fn spell_out(text: &str, names: &[(String, String)]) -> String {
    if names.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (at, _) in text.match_indices('@') {
        if at < copied || !boundary_before(text, at) {
            continue;
        }
        let digits = text[at + 1..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(text.len() - at - 1);
        let user = &text[at + 1..at + 1 + digits];
        let Some((_, name)) = names
            .iter()
            .find(|(known, name)| !user.is_empty() && known == user && !name.is_empty())
        else {
            continue;
        };
        out.push_str(&text[copied..at]);
        out.push('@');
        out.push_str(name);
        copied = at + 1 + digits;
    }
    out.push_str(&text[copied..]);
    out
}

fn mention_at<'m>(text: &str, at: usize, mentions: &'m [Mention]) -> Option<(usize, &'m Mention)> {
    let rest = &text[at + 1..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() < 5 {
        return None;
    }
    let mention = mentions.iter().find(|mention| mention.user == digits)?;
    Some((at + 1 + digits.len(), mention))
}

#[derive(Clone, Copy)]
enum LinkScheme {
    Exact,
    Https,
    Mailto,
}

fn is_link_delimiter(c: char) -> bool {
    c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '{' | '}')
}

fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn starts_with_link_scheme(text: &str) -> bool {
    starts_with_ignore_ascii_case(text, "http://")
        || starts_with_ignore_ascii_case(text, "https://")
        || starts_with_ignore_ascii_case(text, "www.")
        || starts_with_ignore_ascii_case(text, "mailto:")
}

/// Scans the raw link token starting at `at`, keeping brackets opened inside
/// the address (such as `https://en.wikipedia.org/wiki/Rust_(programming_language)`)
/// and stopping before an unmatched closing bracket (such as `(see example.com)`).
fn link_token_end(text: &str, at: usize) -> usize {
    let rest = &text[at..];
    let (mut parens, mut squares) = (0usize, 0usize);
    let offset = rest
        .find(|c: char| {
            let depth = match c {
                '(' | ')' => &mut parens,
                '[' | ']' => &mut squares,
                _ => return is_link_delimiter(c),
            };
            if matches!(c, '(' | '[') {
                *depth += 1;
                false
            } else if *depth > 0 {
                *depth -= 1;
                false
            } else {
                true
            }
        })
        .unwrap_or(rest.len());
    at + offset
}

/// Classifies `text[at..raw_end]` after trimming sentence punctuation and any
/// currently open inline markers (`*`, `_`, `~`) without allocating.
fn classify_link_token(
    text: &str,
    at: usize,
    raw_end: usize,
    open_markers: [bool; 3],
) -> Option<(usize, LinkScheme)> {
    let mut token = &text[at..raw_end];
    while let Some(stripped) = strip_trailing_link_punct(token, open_markers) {
        token = stripped;
    }
    if token.len() < 4 {
        return None;
    }
    let end = at + token.len();
    if starts_with_ignore_ascii_case(token, "http://")
        || starts_with_ignore_ascii_case(token, "https://")
    {
        return (token.len() > 8).then_some((end, LinkScheme::Exact));
    }
    if starts_with_ignore_ascii_case(token, "www.") {
        return Some((end, LinkScheme::Https));
    }
    if starts_with_ignore_ascii_case(token, "mailto:") {
        return Some((end, LinkScheme::Exact));
    }
    if let Some((user, host)) = token.split_once('@')
        && !user.is_empty()
        && !user.contains('/')
        && is_domain(host)
    {
        return Some((end, LinkScheme::Mailto));
    }
    let (host, _) = token.split_once('/').unwrap_or((token, ""));
    if is_domain(host) {
        return Some((end, LinkScheme::Https));
    }
    None
}

/// Parses a web or email address at `at` and returns its end and target,
/// unless the span's `budget` is spent.
fn link_at(text: &str, at: usize, budget: &Budget) -> Option<(usize, String)> {
    if !budget.spend(1) {
        return None;
    }
    let raw_end = link_token_end(text, at);
    budget.spend(raw_end - at);
    let (end, scheme) = classify_link_token(text, at, raw_end, [false; 3])?;
    let token = &text[at..end];
    let target = match scheme {
        LinkScheme::Exact => token.to_owned(),
        LinkScheme::Https => format!("https://{token}"),
        LinkScheme::Mailto => format!("mailto:{token}"),
    };
    Some((end, target))
}

fn strip_trailing_link_punct(token: &str, open_markers: [bool; 3]) -> Option<&str> {
    let last = token.chars().next_back()?;
    let strip = matches!(last, '.' | ',' | ';' | ':' | '!' | '?')
        || (open_markers[0] && last == '*')
        || (open_markers[1] && last == '_')
        || (open_markers[2] && last == '~');
    strip.then(|| &token[..token.len() - last.len_utf8()])
}

/// Whether a token is a hostname without a scheme.
fn is_domain(host: &str) -> bool {
    let host = host.split_once(':').map_or(host, |(name, _)| name);
    let Some((rest, tld)) = host.rsplit_once('.') else {
        return false;
    };
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let tld_ok = match tld.len() {
        2 => ![
            "js", "rs", "py", "ts", "md", "sh", "go", "rb", "cs", "cc", "hs", "ml", "so",
        ]
        .iter()
        .any(|ext| tld.eq_ignore_ascii_case(ext)),
        _ => KNOWN_TLDS
            .iter()
            .any(|known| tld.eq_ignore_ascii_case(known)),
    };
    if !tld_ok {
        return false;
    }
    rest.split('.').all(|label| {
        !label.is_empty()
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    })
}

const KNOWN_TLDS: &[&str] = &[
    "com",
    "net",
    "org",
    "edu",
    "gov",
    "mil",
    "int",
    "info",
    "biz",
    "name",
    "pro",
    "app",
    "dev",
    "io",
    "ai",
    "xyz",
    "site",
    "online",
    "tech",
    "cloud",
    "page",
    "shop",
    "store",
    "blog",
    "news",
    "berlin",
    "rocks",
    "world",
    "live",
    "life",
    "media",
    "email",
    "digital",
    "design",
    "studio",
    "agency",
    "club",
    "social",
    "space",
    "wiki",
    "zone",
    "today",
    "art",
    "fun",
    "one",
    "top",
    "link",
    "lol",
    "eu",
    "asia",
    "travel",
    "museum",
    "coop",
    "jobs",
    "mobi",
    "tel",
    "aero",
    "photos",
    "pics",
    "video",
    "music",
    "games",
    "team",
    "run",
    "ninja",
    "guru",
    "expert",
    "chat",
    "codes",
    "cool",
    "events",
    "health",
    "house",
    "land",
    "law",
    "money",
    "network",
    "party",
    "pub",
    "rest",
    "school",
    "science",
    "software",
    "solutions",
    "systems",
    "tools",
    "toys",
    "works",
    "academy",
    "bar",
    "beer",
    "bio",
    "cafe",
    "camp",
    "care",
    "center",
    "city",
    "coffee",
    "company",
    "fit",
    "fitness",
    "gallery",
    "group",
    "help",
    "host",
    "kitchen",
    "love",
    "market",
    "pizza",
    "press",
    "recipes",
    "review",
    "sale",
    "style",
    "tips",
    "vision",
    "watch",
    "wine",
    "yoga",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_displayed_markup_unicode_and_emoji_without_changing_text() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        theme::apply(&ctx, &crate::theme::Palette::dark());
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let style = Style {
                size: 14.0,
                color: Color32::WHITE,
                secondary: Color32::GRAY,
                link: Color32::BLUE,
                mention: Color32::BLUE,
            };
            let text = layout(ui, "*Hello* İSTANBUL שלום 👩‍💻 hello", &[], &style, 100.0);
            let original = text.galley.text().to_owned();
            assert_eq!(text.search_ranges("HELLO"), vec![0..5, 22..27]);
            assert_eq!(text.search_ranges("i\u{307}stanbul"), vec![6..14]);
            assert_eq!(text.search_ranges("שלום"), vec![15..19]);
            assert_eq!(text.search_ranges("👩‍💻"), vec![20..21]);
            assert!(text.search_ranges("  ").is_empty());
            for range in text.search_ranges("hello") {
                assert!(!bidi::char_bounds_by_row(&text.galley, range.start, range.end).is_empty());
            }
            text.paint_search_matches(ui, Pos2::ZERO, "שלום", Color32::YELLOW);
            assert_eq!(text.galley.text(), original);
        });
        output.textures_delta.clear();
    }

    fn kinds(text: &str) -> Vec<(String, bool, bool, bool, bool)> {
        parse(text, &[])
            .into_iter()
            .map(|span| (span.text, span.bold, span.italic, span.strike, span.mono))
            .collect()
    }

    #[test]
    fn inline_markers_pair_up() {
        assert_eq!(
            kinds("a *bold* and _it_ and ~no~ and `code`"),
            vec![
                ("a ".into(), false, false, false, false),
                ("bold".into(), true, false, false, false),
                (" and ".into(), false, false, false, false),
                ("it".into(), false, true, false, false),
                (" and ".into(), false, false, false, false),
                ("no".into(), false, false, true, false),
                (" and ".into(), false, false, false, false),
                ("code".into(), false, false, false, true),
            ]
        );
    }

    #[test]
    fn addresses_keep_inline_formatting_characters() {
        let all_links = |text: &str| -> Vec<String> {
            parse(text, &[])
                .into_iter()
                .filter_map(|span| span.link)
                .collect()
        };

        let tilde_url = "https://example.com/test~~/token~/example";
        assert_eq!(plain(tilde_url, &[]), tilde_url);
        assert_eq!(all_links(tilde_url), vec![tilde_url]);
        let spans = parse(tilde_url, &[]);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text, tilde_url);
        assert_eq!(spans[0].link.as_deref(), Some(tilde_url));
        assert!(!spans[0].strike);

        for (input, expected_url) in [
            (
                "https://example.com/_foo_/bar",
                "https://example.com/_foo_/bar",
            ),
            (
                "https://example.com/*foo*/bar",
                "https://example.com/*foo*/bar",
            ),
            (
                "https://example.com/~user/a~b~c?x=_1_&y=*2*",
                "https://example.com/~user/a~b~c?x=_1_&y=*2*",
            ),
            ("https://example.com/token~", "https://example.com/token~"),
            ("https://example.com/path_", "https://example.com/path_"),
            (
                "example.com/test~~/token~/example",
                "https://example.com/test~~/token~/example",
            ),
            ("www.example.com/_a_/b", "https://www.example.com/_a_/b"),
            ("user._name_@example.com", "mailto:user._name_@example.com"),
        ] {
            assert_eq!(plain(input, &[]), input);
            assert_eq!(all_links(input), vec![expected_url]);
            let spans = parse(input, &[]);
            assert_eq!(spans.len(), 1, "expected single link span for {input}");
            assert!(!spans[0].bold && !spans[0].italic && !spans[0].strike);
        }

        let struck = parse(&format!("~{tilde_url}~"), &[]);
        assert_eq!(struck.len(), 1);
        assert_eq!(struck[0].text, tilde_url);
        assert_eq!(struck[0].link.as_deref(), Some(tilde_url));
        assert!(struck[0].strike);

        let bold = parse("*https://example.com/*foo*/bar*", &[]);
        assert_eq!(bold.len(), 1);
        assert_eq!(bold[0].text, "https://example.com/*foo*/bar");
        assert!(bold[0].bold);

        let transition = "*bold _unclosed* https://example.com/path_*";
        let spans = parse(transition, &[]);
        assert_eq!(
            plain(transition, &[]),
            "bold _unclosed https://example.com/path_*"
        );
        assert_eq!(all_links(transition), vec!["https://example.com/path_*"]);
        assert!(spans.iter().all(|span| !span.italic));
    }

    #[test]
    fn unmatched_markers_with_long_suffixes_stay_linear() {
        let repeated_underscore = "_a!".repeat(2_000);
        assert_eq!(plain(&repeated_underscore, &[]), repeated_underscore);
        let repeated_star_and_slashes = format!("{}{}", "*a ".repeat(1_000), "a/".repeat(5_000));
        assert_eq!(
            plain(&repeated_star_and_slashes, &[]),
            repeated_star_and_slashes
        );
        let long_openers = "*a _a ~a ".repeat(30_000);
        let started = std::time::Instant::now();
        assert_eq!(plain(&long_openers, &[]), long_openers);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn stray_markers_stay_literal() {
        assert_eq!(plain("2 * 3 = 6", &[]), "2 * 3 = 6");
        assert_eq!(plain("snake_case_name", &[]), "snake_case_name");
        assert_eq!(plain("*unclosed", &[]), "*unclosed");
        assert_eq!(plain("* Guestlist", &[]), "•  Guestlist");
    }

    #[test]
    fn blocks_and_lists() {
        let spans = parse("> quoted\n- one\n```\nlet x = 1;\n```", &[]);
        assert_eq!(spans[0].text, "▎ ");
        assert!(spans[0].quote);
        assert_eq!(spans[1].text, "quoted");
        assert!(spans.iter().any(|span| span.text == "•  "));
        assert!(
            spans
                .iter()
                .any(|span| span.mono && span.text == "let x = 1;")
        );
    }

    #[test]
    fn greater_than_without_a_space_stays_literal() {
        for text in [">.<", ">", ">quoted", ">= 3", ">\ttext", "hello\n>.<"] {
            assert_eq!(plain(text, &[]), text);
            assert!(parse(text, &[]).iter().all(|span| !span.quote));
        }
    }

    #[test]
    fn a_quote_requires_a_greater_than_and_space_at_line_start() {
        let spans = parse("> *quoted*\n> >.<\n> ", &[]);
        assert_eq!(plain("> *quoted*\n> >.<\n> ", &[]), "▎ quoted\n▎ >.<\n▎ ");
        assert!(
            spans
                .iter()
                .any(|span| span.quote && span.bold && span.text == "quoted")
        );
        assert!(spans.iter().any(|span| span.quote && span.text == ">.<"));
        for text in ["text > quoted", " > quoted"] {
            assert_eq!(plain(text, &[]), text);
            assert!(parse(text, &[]).iter().all(|span| !span.quote));
        }
    }

    #[test]
    fn addresses_are_found_with_and_without_a_scheme() {
        let links = |text: &str| -> Vec<String> {
            parse(text, &[])
                .into_iter()
                .filter_map(|span| span.link)
                .collect()
        };
        assert_eq!(links("see https://a.b/c?d=1."), vec!["https://a.b/c?d=1"]);
        assert_eq!(
            links("go to spotifast.rocks!"),
            vec!["https://spotifast.rocks"]
        );
        assert_eq!(
            links("mail hello@section8berlin.com or dm"),
            vec!["mailto:hello@section8berlin.com"]
        );
        assert_eq!(
            links("(www.rust-lang.org)"),
            vec!["https://www.rust-lang.org"]
        );
        assert!(links("version 0.3.0 of main.rs and e.g. this").is_empty());
        assert!(links("abchttp://x").is_empty());
    }

    #[test]
    fn addresses_keep_the_brackets_they_open() {
        let links = |text: &str| -> Vec<String> {
            parse(text, &[])
                .into_iter()
                .filter_map(|span| span.link)
                .collect()
        };
        assert_eq!(
            links("https://example.com/testing(testing)"),
            vec!["https://example.com/testing(testing)"]
        );
        assert_eq!(
            links("read https://en.wikipedia.org/wiki/Foo_(bar)."),
            vec!["https://en.wikipedia.org/wiki/Foo_(bar)"]
        );
        assert_eq!(
            links("(see https://en.wikipedia.org/wiki/Foo_(bar))"),
            vec!["https://en.wikipedia.org/wiki/Foo_(bar)"]
        );
        assert_eq!(
            links("(see https://example.com)"),
            vec!["https://example.com"]
        );
        assert_eq!(
            links("[https://example.com/a[1]]"),
            vec!["https://example.com/a[1]"]
        );
        assert_eq!(
            links("example.com/a(b)c, then"),
            vec!["https://example.com/a(b)c"]
        );
        let spans = parse("(see https://example.com)", &[]);
        assert_eq!(spans.last().map(|span| span.text.as_str()), Some(")"));
    }

    #[test]
    fn phone_numbers_become_links_without_linking_tax_ids() {
        let links = |text: &str| -> Vec<String> {
            parse(text, &[])
                .into_iter()
                .filter_map(|span| span.link)
                .collect()
        };
        assert_eq!(
            links("CPF 000.000.000-00; call 000 0000-0000 or +00 (00) 00000-0000."),
            vec!["tel:00000000000", "tel:+0000000000000"]
        );
        assert_eq!(links("Call (212) 555-1212"), vec!["tel:2125551212"]);
        assert_eq!(
            parse("Call (212) 555-1212", &[])
                .into_iter()
                .find(|span| span.link.is_some())
                .unwrap()
                .text,
            "(212) 555-1212"
        );
        assert_eq!(links("Call +1 (212) 555-1212"), vec!["tel:+12125551212"]);
        let spans = parse("Call +1 (212) 555-1212", &[]);
        assert_eq!(
            spans.iter().find(|span| span.link.is_some()).unwrap().text,
            "+1 (212) 555-1212"
        );
        assert!(links("Date 2026-10-01").is_empty());
        assert!(links("Date (2026-10-01)").is_empty());
        assert!(links("Date 2026-10-01 12:30").is_empty());
        assert_eq!(links("Date 2026-10-01 1234567"), vec!["tel:1234567"]);
        assert!(links("Reference 12345678-90123456").is_empty());
        assert_eq!(
            links("1234567@example.com"),
            vec!["mailto:1234567@example.com"]
        );
        assert_eq!(
            links("1234567890123456@example.com"),
            vec!["mailto:1234567890123456@example.com"]
        );
        assert!(links("id 000000; long id 0000000000000000").is_empty());
        assert!(links("abc00000000000").is_empty());
    }

    #[test]
    fn a_forward_spells_out_the_people_it_names() {
        let names = [
            ("100000000001".to_owned(), "Ada Lovelace".to_owned()),
            ("4915700000002".to_owned(), "+49 157 00000002".to_owned()),
        ];
        assert_eq!(
            spell_out("@100000000001 and (@4915700000002), see @all", &names),
            "@Ada Lovelace and (@+49 157 00000002), see @all"
        );
        assert_eq!(
            spell_out(
                "@1000000000012 a@100000000001 @999999999 @100000000001.",
                &names
            ),
            "@1000000000012 a@100000000001 @999999999 @Ada Lovelace."
        );
        assert_eq!(spell_out("@", &names), "@");
        assert_eq!(spell_out("@100000000001", &[]), "@100000000001");
    }

    #[test]
    fn mentions_become_names() {
        let mentions = [Mention {
            user: "174057861464188".into(),
            name: "+49 176 31141665".into(),
        }];
        let spans = parse("20:00 @174057861464188 (no pronouns)", &mentions);
        let mention = spans.iter().find(|span| span.mention).expect("mention");
        assert_eq!(mention.text, "@+49 176 31141665");
        assert_eq!(
            plain("hi @174057861464188", &mentions),
            "hi @+49 176 31141665"
        );
        assert_eq!(plain("hi @123", &mentions), "hi @123");
    }

    #[test]
    fn long_runs_of_markers_and_brackets_parse_in_moments() {
        let started = std::time::Instant::now();
        for unit in ["(", "*a ", "_a ", "~a ", "+ ", "- ("] {
            let text = unit.repeat(30_000);
            plain(&text, &[]);
            links(&text);
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn an_opener_without_a_later_closer_stays_plain() {
        assert_eq!(plain("*a *b", &[]), "*a *b");
        assert_eq!(plain("*a* b", &[]), "a b");
        assert_eq!(plain("_a_ ~b~", &[]), "a b");
    }

    /// A marker opened inside another and runs of address fragments were read
    /// again from each character: one line of WhatsApp's 65,536 characters
    /// took seconds, every frame it was drawn.
    #[test]
    fn crafted_lines_of_nested_markers_or_address_fragments_parse_in_moments() {
        const LONG: usize = 100_000;
        let fill = |unit: &str| unit.repeat(LONG / unit.len());
        let nested = format!("_x {} x_", fill("*a "));
        let started = std::time::Instant::now();
        assert_eq!(plain(&nested, &[]), nested[1..nested.len() - 1]);
        assert!(
            parse(&nested, &[])
                .iter()
                .all(|span| span.italic && !span.bold)
        );
        for unit in ["a.", "a@", "a/", "a:", "a-.", "a_b."] {
            let text = fill(unit);
            assert_eq!(plain(&text, &[]), text, "{unit}");
            assert!(links(&text).is_empty(), "{unit}");
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }

    /// Long lines of address candidates parse quickly even when each
    /// candidate leaves work the read counter never sees.
    #[test]
    fn a_long_line_of_candidates_parses_quickly() {
        let brackets =
            |host: &str| format!("{}a@{}{}", "a(".repeat(20_000), host, ")".repeat(20_000));
        for line in [
            "a@b.".repeat(200_000),
            format!("{}b.com", "a_".repeat(400_000)),
            brackets("b".repeat(40_000).as_str()),
            brackets(&format!("{}b.invalid:80", "b".repeat(40_000))),
        ] {
            let started = std::time::Instant::now();
            parse(&line, &[]);
            assert!(
                started.elapsed() < std::time::Duration::from_secs(5),
                "{:?} in a line of {} characters",
                started.elapsed(),
                line.len()
            );
        }
    }

    /// The cap on scanning leaves long ordinary lines alone.
    #[test]
    fn long_ordinary_lines_keep_every_link_and_marker() {
        let addresses: String = (0..3_000)
            .map(|n| format!("see https://example.com/{n}, "))
            .collect();
        assert_eq!(links(&addresses).len(), 3_000);
        let emphasis = format!("_x {} x_", "*b* ".repeat(5_000));
        let spans = parse(&emphasis, &[]);
        assert_eq!(spans.iter().filter(|span| span.bold).count(), 5_000);
        assert!(spans.iter().all(|span| span.italic));
    }

    fn style() -> Style {
        Style {
            size: 14.0,
            color: Color32::WHITE,
            secondary: Color32::GRAY,
            link: Color32::LIGHT_BLUE,
            mention: Color32::GREEN,
        }
    }

    fn cached(ctx: &egui::Context) -> usize {
        cache(ctx).lock().unwrap().entries.len()
    }

    /// A text drawn frame after frame is parsed once, at any width, and lays
    /// out the same as a fresh parse; another text, style or mention list is
    /// a parse of its own.
    #[test]
    fn a_drawn_text_is_parsed_once_and_laid_out_the_same() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let text = "*bold* and https://example.com with @Ada 😀";
        let mentions = [Mention {
            user: "ada".into(),
            name: "Ada".into(),
        }];
        let mut laid = Vec::new();
        for width in [300.0, 300.0, 120.0] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let text = layout(ui, text, &mentions, &style(), width);
                laid.push((
                    text.galley.text().to_owned(),
                    text.galley.rows.len(),
                    text.links.clone(),
                    text.placements.clone(),
                    text.accessible_text.clone(),
                ));
            });
            output.textures_delta.clear();
        }
        assert_eq!(cached(&ctx), 1, "one parse for one text");
        assert_eq!(laid[0], laid[1]);
        assert!(laid[2].1 > laid[0].1, "the narrower width wraps more");
        let fresh = {
            let mut fresh = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let prepared = prepare(ui, text, &mentions, &style());
                fresh = Some((prepared.job.text, prepared.links, prepared.placements));
            });
            output.textures_delta.clear();
            fresh.unwrap()
        };
        assert_eq!(
            fresh,
            (laid[0].0.clone(), laid[0].2.clone(), laid[0].3.clone())
        );

        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            layout(ui, "another text", &mentions, &style(), 300.0);
            layout(ui, text, &[], &style(), 300.0);
            let bigger = Style {
                size: 20.0,
                ..style()
            };
            layout(ui, text, &mentions, &bigger, 300.0);
        });
        output.textures_delta.clear();
        assert_eq!(cached(&ctx), 4);
        fonts_changed(&ctx);
        assert_eq!(cached(&ctx), 0, "new fonts parse again");
    }

    /// The cache stays bounded: past its size, texts not drawn in the last
    /// two frames go, and the ones on screen stay.
    #[test]
    fn the_parse_cache_keeps_only_what_is_drawn_once_full() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for index in 0..CACHE_ENTRIES {
                layout(ui, &format!("old {index}"), &[], &style(), 300.0);
            }
        });
        output.textures_delta.clear();
        assert_eq!(cached(&ctx), CACHE_ENTRIES);
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                layout(ui, "on screen", &[], &style(), 300.0);
            });
            output.textures_delta.clear();
        }
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            layout(ui, "on screen", &[], &style(), 300.0);
            layout(ui, "new", &[], &style(), 300.0);
        });
        output.textures_delta.clear();
        assert_eq!(cached(&ctx), 2, "only what the last frames drew stays");
    }
}

#[cfg(test)]
mod monospace_tests {
    use super::*;

    fn mono(text: &str) -> Vec<(String, bool)> {
        parse(text, &[])
            .into_iter()
            .map(|span| (span.text, span.mono))
            .collect()
    }

    #[test]
    fn triple_backticks_mark_monospace_on_a_line() {
        assert_eq!(
            mono("say ```hello``` now"),
            vec![
                ("say ".into(), false),
                ("hello".into(), true),
                (" now".into(), false),
            ]
        );
        assert_eq!(mono("```hello```"), vec![("hello".into(), true)]);
        // Preserve all text after an unmatched marker.
        assert_eq!(
            mono("```a```\nb"),
            vec![
                ("a".into(), true),
                ("\n".into(), false),
                ("b".into(), false)
            ]
        );
    }

    #[test]
    fn a_fence_line_still_opens_a_block() {
        let spans = mono("```\ncode\n```\nafter");
        assert!(spans.iter().any(|(text, mono)| text == "code" && *mono));
        assert!(spans.iter().any(|(text, mono)| text == "after" && !*mono));
    }

    #[test]
    fn web_links_are_listed_once_without_mail_addresses() {
        assert_eq!(
            links("see https://a.b/c, then spotifast.rocks and https://a.b/c again"),
            vec!["https://a.b/c", "https://spotifast.rocks"]
        );
        assert!(links("mail hello@section8berlin.com or nothing").is_empty());
        assert!(links("version 0.3.0 of main.rs").is_empty());
    }

    #[test]
    fn oversized_number_before_at_stays_linear_and_keeps_email() {
        let digits = "1".repeat(8_000);
        let input = format!("{digits}@example.com");
        let started = std::time::Instant::now();
        let spans = parse(&input, &[]);
        assert!(
            started.elapsed() < std::time::Duration::from_millis(250),
            "quadratic phone probe on oversized number before @"
        );
        assert!(
            spans
                .iter()
                .any(|span| span.link.as_deref() == Some(format!("mailto:{input}").as_str())),
            "still parses the email address"
        );
    }
}
