//! A soft-wrapped draft. Ordinary text and Architect scripts use the GPUI
//! platform input handler, including dictation, input methods and paste.
//! Keep byte offsets internally. Native text services speak UTF-16.
use super::*;
use gpui::{
    Bounds, ClipboardItem, Div, ElementInputHandler, EntityInputHandler, HighlightStyle, Pixels,
    Point, StyledText, TextLayout, UTF16Selection, canvas, fill, point, rgba,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const LIMIT: usize = 550;
// Change::evaluate checks the UTF-8 body, excluding the command prefix.
const JS_BYTES: usize = crate::data::RULE_BYTES;
const LINE: f32 = 24.;
#[derive(Default, Clone)]
struct Buffer {
    text: String,
    head: usize,
    tail: usize,
}
type PaintedText = Rc<RefCell<Option<(TextLayout, Range<usize>)>>>;

#[derive(Default)]
pub(super) struct Draft {
    content: Buffer,
    guest: bool,
    pub(super) rejected: Option<&'static str>,
    marked: Option<Range<usize>>,
    undo: Vec<Buffer>,
    redo: Vec<Buffer>,
    layout: PaintedText,
}
fn byte(s: &str, offset: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        n += c.len_utf16();
        if n > offset {
            return i;
        }
    }
    s.len()
}
fn bytes(s: &str, r: Range<usize>) -> Range<usize> {
    byte(s, r.start)..byte(s, r.end.max(r.start))
}
impl Draft {
    pub(super) fn text(&self) -> &str {
        &self.content.text
    }
    fn utf(&self, i: usize) -> usize {
        self.text()[..i].encode_utf16().count()
    }
    fn native(&self, r: Range<usize>) -> Range<usize> {
        self.utf(r.start)..self.utf(r.end)
    }
    fn selection(&self) -> Range<usize> {
        let Buffer { head, tail, .. } = self.content;
        head.min(tail)..head.max(tail)
    }
    fn select(&mut self, r: Range<usize>) {
        self.content.tail = r.start;
        self.content.head = r.end;
    }
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
    pub(super) fn for_mode(mode: Mode) -> Self {
        Self {
            guest: matches!(mode, Mode::Chat(Channel::Guest(_))),
            ..Self::default()
        }
    }
    pub(super) fn take(&mut self) -> Option<String> {
        // Enter after a failed paste must not send even a previously valid prefix.
        self.rejected
            .is_none()
            .then(|| std::mem::take(self).content.text)
    }
    pub(super) fn script_size(&self) -> Option<String> {
        let code = self.text().trim_start().strip_prefix("js:")?;
        (!self.guest).then(|| format!("JS   {} / {JS_BYTES} bytes", code.len()))
    }
    pub(super) fn insert(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        mark: bool,
        selection: Option<Range<usize>>,
    ) {
        let editing = self.marked.is_some();
        let r = range
            .map(|r| bytes(self.text(), r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection());
        let left = &self.text()[..r.start];
        let right = &self.text()[r.end..];
        // Detect the prefix across the replacement boundaries, including a
        // body pasted after a typed "js:". Never partially apply an edit.
        let mut source = left.chars().chain(text.chars()).chain(right.chars());
        // Keep leading whitespace within the prose budget too.
        let script = !self.guest
            && source
                .by_ref()
                .take(LIMIT + 3)
                .skip_while(|c| c.is_whitespace())
                .take(3)
                .eq("js:".chars());
        if script && source.take(JS_BYTES + 1).map(char::len_utf8).sum::<usize>() > JS_BYTES {
            self.rejected = Some("Not inserted · JS limit 12 KiB · Edit again or Esc");
            return;
        }
        let mut next = String::new();
        let mut append = |s: &str| {
            if script {
                next.push_str(s);
            } else {
                next.extend(
                    s.chars()
                        .map(|c| if c.is_whitespace() { ' ' } else { c })
                        .filter(|c| !c.is_control())
                        .take(LIMIT + 1),
                );
            }
            next.len()
        };
        let a = append(left);
        let b = append(text);
        append(right);
        if !script && next.chars().count() > LIMIT {
            self.rejected = Some("Not inserted · 550 characters max · Edit again or Esc");
            return;
        }
        // Dropping controls from ordinary prose must never create a command.
        if (script && text.contains('\0'))
            || (!script && !self.guest && next.trim_start().starts_with("js:"))
        {
            self.rejected = Some("Not inserted · Remove control characters and try again");
            return;
        }
        if self.rejected.is_some() && next == self.text() {
            return;
        }
        self.rejected = None;
        if !editing {
            if self.undo.len() == 32 {
                self.undo.remove(0);
            }
            self.undo.push(self.content.clone());
            self.redo.clear();
        }
        self.content.text = next;
        self.marked = (mark && a < b).then_some(a..b);
        let caret = selection
            .map(|s| {
                let inside = bytes(&self.text()[a..b], s);
                a + inside.start..a + inside.end
            })
            .unwrap_or(b..b);
        self.select(caret);
        self.layout.borrow_mut().take();
    }
    fn preview(&self) -> (String, Range<usize>) {
        // Keep long dictation around the insertion point, with enough room
        // above the field for the other person's last words on small screens.
        let text = self.text();
        let head = self.content.head;
        let after = text[head..].chars().count().min(55);
        let first = text[..head]
            .char_indices()
            .rev()
            .nth(180 - after)
            .map_or(0, |(i, c)| i + c.len_utf8());
        let last = first
            + text[first..]
                .char_indices()
                .nth(180)
                .map_or(text.len() - first, |x| x.0);
        // GPUI splits on LF. Keep display byte offsets identical to the
        // original for clicks, selections and platform text services.
        let mut display = text[first..last]
            .replace("\r\n", " \n")
            .replace('\r', "\n")
            .replace('\t', " ")
            .replace(['\u{2028}', '\u{2029}'], "  \n");
        let caret = head - first;
        let start = display[..caret]
            .rmatch_indices('\n')
            .nth(2)
            .map_or(0, |(i, _)| i + 1);
        let end = display[caret..]
            .match_indices('\n')
            .nth(1)
            .map_or(display.len(), |(i, _)| caret + i);
        let end = text.floor_char_boundary(first + end) - first;
        display.truncate(end);
        display.drain(..start);
        (display, first + start..first + end)
    }
    fn boundary(&self, back: bool, word: bool) -> usize {
        let at = self.content.head;
        if back {
            let left = &self.text()[..at];
            if word {
                left.unicode_word_indices().next_back().map_or(0, |x| x.0)
            } else {
                left.grapheme_indices(true).next_back().map_or(0, |x| x.0)
            }
        } else {
            let right = &self.text()[at..];
            at + if word {
                right
                    .unicode_word_indices()
                    .next()
                    .map_or(right.len(), |(i, s)| i + s.len())
            } else {
                right.graphemes(true).next().map_or(0, str::len)
            }
        }
    }
    pub(super) fn shortcut(&mut self, e: &KeyDownEvent, cx: &mut Context<Host>) -> bool {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let cmd = m.platform || m.control;
        let selected = self.selection();
        match key {
            "v" if cmd => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.insert(None, &text, false, None);
                }
            }
            "a" if cmd => self.select(0..self.text().len()),
            "c" | "x" if cmd => {
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.text()[selected].to_owned(),
                    ));
                    if key == "x" {
                        self.insert(None, "", false, None);
                    }
                }
            }
            "z" if cmd => {
                let (src, dst) = if m.shift {
                    (&mut self.redo, &mut self.undo)
                } else {
                    (&mut self.undo, &mut self.redo)
                };
                if let Some(previous) = src.pop() {
                    dst.push(std::mem::replace(&mut self.content, previous));
                    self.layout.borrow_mut().take();
                    self.marked = None;
                    self.rejected = None;
                }
            }
            "left" | "right" | "home" | "end" | "backspace" | "delete" => {
                let back = matches!(key, "left" | "home" | "backspace");
                let erase = matches!(key, "backspace" | "delete");
                let to = if m.platform || matches!(key, "home" | "end") {
                    if back { 0 } else { self.text().len() }
                } else if !m.shift && !selected.is_empty() {
                    if back { selected.start } else { selected.end }
                } else {
                    self.boundary(back, m.alt || m.control)
                };
                if erase {
                    if selected.is_empty() {
                        self.content.head = to;
                    }
                    if !self.selection().is_empty() {
                        self.insert(None, "", false, None);
                    }
                } else {
                    self.content.head = to;
                    if !m.shift {
                        self.content.tail = to;
                    }
                    self.marked = None;
                }
            }
            _ => return false,
        }
        true
    }
    fn at(&self, p: Point<Pixels>) -> Option<usize> {
        let slot = self.layout.borrow();
        let (layout, range) = slot.as_ref()?;
        if !layout.bounds().contains(&p) {
            return None;
        }
        let i = layout.index_for_position(p).unwrap_or_else(|i| i);
        Some(
            self.text()
                .floor_char_boundary((range.start + i).min(range.end)),
        )
    }
    pub(super) fn click(&mut self, e: &MouseDownEvent) {
        if let Some(i) = self.at(e.position) {
            if e.click_count >= 2 {
                let r = self
                    .text()
                    .unicode_word_indices()
                    .find(|(a, w)| i >= *a && i <= *a + w.len())
                    .map(|(a, w)| a..a + w.len());
                self.select(r.unwrap_or(i..i));
            } else {
                self.content.head = i;
                if !e.modifiers.shift {
                    self.content.tail = i
                }
            }
        }
    }
    pub(super) fn drag(&mut self, e: &MouseMoveEvent) -> bool {
        if e.pressed_button == Some(MouseButton::Left)
            && let Some(i) = self.at(e.position)
        {
            self.content.head = i;
            return true;
        }
        false
    }
}

impl Host {
    pub(super) fn writing(&self) -> bool {
        !self.book.open
            && !self.graphics_menu.open
            && self
                .game
                .as_ref()
                .is_some_and(|g| matches!(g.mode, Mode::Chat(_)) && g.r.outcome == 0)
    }
    fn changed(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    pub(super) fn editor(&self, cx: &Context<Self>) -> Option<Div> {
        if !self.writing() {
            return None;
        }
        let d = &self.draft;
        let placeholder = if self.game.as_ref()?.mode == Mode::Chat(Channel::Architect) {
            let g = self.game.as_ref()?;
            if !g.queue.is_empty() {
                "Change the dream…"
            } else if g.set.depth == dream_layers::Depth::Hotel
                && g.director.pending.iter().any(|c| c.id == "portrait")
            {
                "Change the dream…  Try “after the photo, make it snow”"
            } else {
                "Change the dream…  Try “lights out in 10 seconds”"
            }
        } else {
            "Say something…"
        };
        let text = d.text();
        let head = d.content.head;
        let (mut display, shown) = d.preview();
        let (first, last) = (shown.start, shown.end);
        let selection = d.selection();
        let region = d.marked.clone().unwrap_or(selection.clone());
        let highlight = region.start.max(first).saturating_sub(first)
            ..region.end.min(last).saturating_sub(first);
        let color = if d.marked.is_some() {
            0xc98a5258
        } else {
            0xdec08a48
        };
        if text.is_empty() {
            display.push_str(placeholder);
        }
        let script = d.script_size().is_some();
        let label = StyledText::new(display).with_highlights((!highlight.is_empty()).then(|| {
            (
                highlight,
                HighlightStyle {
                    background_color: Some(rgba(color).into()),
                    ..Default::default()
                },
            )
        }));
        let layout = label.layout().clone();
        let cached = d.layout.clone();
        let focus = self.focus.clone();
        let entity = cx.entity();
        let cursor = selection.is_empty();
        let input = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                if cursor
                    && focus.is_focused(window)
                    && let Some(p) = layout.position_for_index(head - first)
                {
                    window.paint_quad(fill(
                        Bounds::new(p + point(px(0.), px(2.)), size(px(1.5), px(LINE - 4.))),
                        rgb(hud::GOLD),
                    ));
                }
                *cached.borrow_mut() = Some((layout, first..last));
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        Some(
            div()
                .relative()
                .cursor_text()
                .w_full()
                .font_family(if script { hud::SANS } else { hud::SERIF })
                .text_size(px(if script { 17.5 } else { 20. }))
                .line_height(px(LINE))
                .my(px(10.))
                .text_color(rgb(if text.is_empty() {
                    hud::DIM
                } else {
                    hud::CREAM
                }))
                .child(label)
                .child(input),
        )
    }
}
impl EntityInputHandler for Host {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let s = self.draft.text();
        let range = bytes(s, r);
        *actual = Some(self.draft.native(range.clone()));
        Some(s[range].to_owned())
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.draft.utf(self.draft.text().len()))
    }
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.writing()
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let d = &self.draft;
        self.writing().then(|| UTF16Selection {
            range: d.native(d.selection()),
            reversed: d.content.head < d.content.tail,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        self.draft.select(bytes(self.draft.text(), r));
        self.changed(w, cx)
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.draft.marked.clone().map(|r| self.draft.native(r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.draft.marked = None;
        self.changed(w, cx)
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.writing() {
            self.draft.insert(r, s, false, None);
            self.changed(w, cx)
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        caret: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.writing() {
            self.draft.insert(r, s, true, caret);
            self.changed(w, cx)
        }
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let d = &self.draft;
        let cached = d.layout.borrow();
        let Some((layout, shown)) = cached.as_ref() else {
            return Some(bounds);
        };
        let pos = |n| {
            layout.position_for_index(byte(d.text(), n).clamp(shown.start, shown.end) - shown.start)
        };
        let p = pos(r.start)?;
        let q = pos(r.end)?;
        Some(Bounds::new(
            p,
            size(
                if q.y == p.y {
                    (q.x - p.x).max(px(1.))
                } else {
                    bounds.right() - p.x
                },
                px(LINE),
            ),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.draft.at(p).map(|i| self.draft.utf(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compose_replace_and_select_in_native_units() {
        let mut d = Draft::default();
        d.insert(None, "🫧 What did ", false, None);
        d.insert(None, "みら", true, Some(1..2));
        assert_eq!(d.native(d.selection()), 13..14);
        d.insert(None, "Mira", false, None);
        d.insert(None, " say?", false, None);
        d.insert(Some(12..16), "Ada", false, None);
        assert_eq!(d.text(), "🫧 What did Ada say?");
        assert_eq!(d.native(d.selection()), 15..15);
        d.select(0..d.text().len());
        d.insert(None, "🕵️‍♀️", false, None);
        assert_eq!(d.boundary(true, false), 0);
        let fill = LIMIT - d.text().chars().count();
        d.insert(None, &"é".repeat(fill), false, None);
        assert_eq!(d.text().chars().count(), LIMIT);
        d.insert(None, "é", false, None);
        assert!(d.rejected.is_some());
        assert_eq!(d.text().chars().count(), LIMIT);
    }

    #[test]
    fn reject_whole_edit_and_keep_native_selection() {
        let mut d = Draft::default();
        d.insert(None, "j\0s:w.gravity=0", false, None);
        assert!(d.take().is_none());
        d.insert(None, "js:w.gravity=0; // 🫧", false, None);
        let original = d.text().to_owned();
        let end = d.utf(original.len());
        d.insert(None, &"🫧".repeat(JS_BYTES / "🫧".len()), false, None);
        assert_eq!(d.text(), original);
        assert_eq!(d.native(d.selection()), end..end);
        assert_eq!(d.undo.len(), 1);
        assert!(d.take().is_none());
        d.insert(None, "", false, None);
        assert!(d.take().is_none());
        d.insert(None, "\0", false, None);
        assert!(d.take().is_none());
        d.insert(Some(end - 2..end), "雪", false, None);
        assert_eq!(d.take().unwrap(), "js:w.gravity=0; // 雪");
    }

    #[test]
    fn prose_stays_single_line_and_guest_text_is_never_code() {
        let mut d = Draft::for_mode(Mode::Chat(Channel::Guest(0)));
        d.insert(None, "js:hello\nthere\t🌖", false, None);
        assert_eq!(d.text(), "js:hello there 🌖");
        assert!(d.script_size().is_none());
        d.select(0..d.text().len());
        d.insert(None, &"月".repeat(551), false, None);
        assert!(d.take().is_none());
        assert_eq!(d.text(), "js:hello there 🌖");
        d.insert(None, "hi\nMira", false, None);
        assert_eq!(d.take().unwrap(), "hi Mira");
    }

    #[test]
    fn script_preview_tracks_native_caret_without_growing_the_panel() {
        let mut d = Draft::default();
        d.insert(None, "js:", false, None);
        let draft = format!("js:{}", "🫧\r\n\t雪\n\u{2028}次\u{2029}".repeat(100));
        d.insert(None, &draft[3..], false, None);
        assert_eq!(d.text(), draft);
        for head in draft.char_indices().map(|(i, _)| i).chain([draft.len()]) {
            d.select(head..head);
            let (display, shown) = d.preview();
            assert!(shown.start <= head && head <= shown.end);
            assert_eq!(shown.len(), display.len());
            assert!(draft.get(shown.clone()).is_some());
            assert!(display.is_char_boundary(head - shown.start));
            assert!(display.split('\n').count() <= 4);
            assert_eq!(bytes(d.text(), d.native(d.selection())), head..head);
        }
        d.select(7..7);
        assert_eq!(d.boundary(false, false), 9);
        d.select(9..9);
        assert_eq!(d.boundary(true, false), 7);
    }

    #[test]
    fn paste_script_and_parse() {
        use crate::{
            data::{Change, Dream, Mood},
            queue::When,
        };
        let w = Mood::new(&Dream::new(42));
        let mut d = Draft::default();
        let code = "w.gravity=0; // low gravity\ninSeconds(1,\"w.gravity=1\")";
        let unicode = code.replace('\n', " 🔆\r\n");
        let full = format!("{}{}", " ".repeat(JS_BYTES - unicode.len()), unicode);
        for (prefix, body) in [("js:", code), ("  js:", full.as_str())] {
            d.insert(None, &format!("{prefix}{body}"), false, None);
            let request = d.take().unwrap();
            let source = request.trim().strip_prefix("js:").unwrap();
            assert_eq!(source, body);
            let change = Change::parse(&w, source).unwrap();
            assert_eq!(change.w.gravity, 0.);
            let plans = change.deferred.unwrap();
            assert_eq!(plans.len(), 1);
            assert_eq!(plans[0].when, When::Seconds(1));
            assert_eq!(plans[0].code, "w.gravity=1");
        }
        let oversized = format!("{full};");
        assert!(Change::parse(&w, &oversized).is_err());
        d.insert(None, &format!("js:{oversized}"), false, None);
        assert!(d.text().is_empty());
        assert!(d.take().is_none());
    }
}
