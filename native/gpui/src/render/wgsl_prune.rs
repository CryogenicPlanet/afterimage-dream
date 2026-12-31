//! Specialize and prune concatenated WGSL before naga parses it.
//!
//! Each render pipeline compiles a single-entry-point module containing only
//! the declarations it can reach after folding known boolean parameters
//! (`CORE_ONLY`, `MADE_LIGHTS`, `person`, `covered`, `clip`, `has_floor`,
//! `optical`, `worked`, `streets`). Single-entry-point modules without
//! overrides also skip naga's per-pipeline clone, compaction and
//! re-validation pass in wgpu-hal.

use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Stage {
    Vertex,
    Fragment,
    Compute,
}

#[derive(Clone, Debug)]
enum Kind {
    Header,
    Fn { name: String, stage: Option<Stage> },
    Decl { name: String },
}

#[derive(Clone, Debug)]
struct Item {
    kind: Kind,
    source: String,
    idents: Vec<String>,
}

/// Parsed top-level WGSL declarations from a concatenated shader family.
pub(super) struct Library {
    items: Vec<Item>,
    by_name: HashMap<String, Vec<usize>>,
    entry_points: HashMap<(Stage, String), usize>,
}

/// Constant specialization bindings for one generated shader module.
pub(super) struct Spec<'a> {
    pub stage: Stage,
    pub entry_point: &'a str,
    pub globals: &'a [(&'a str, bool)],
    /// Function-scoped boolean parameter overrides: `(fn_name, &[(param, value)])`.
    pub fn_bools: &'a [(&'a str, &'a [(&'a str, bool)])],
    /// Function-scoped `u32` constant overrides: `(fn_name, &[(param, value)])`.
    pub fn_u32s: &'a [(&'a str, &'a [(&'a str, u32)])],
    pub prefix: &'a str,
}

impl Library {
    pub(super) fn parse(source: &str) -> Self {
        let items = split_items(source);
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut entry_points: HashMap<(Stage, String), usize> = HashMap::new();
        for (idx, item) in items.iter().enumerate() {
            match &item.kind {
                Kind::Header => {}
                Kind::Fn { name, stage: Some(st) } => {
                    entry_points.insert((*st, name.clone()), idx);
                }
                Kind::Fn { name, stage: None } | Kind::Decl { name } => {
                    by_name.entry(name.clone()).or_default().push(idx);
                }
            }
        }
        Self {
            items,
            by_name,
            entry_points,
        }
    }

    /// Emit a single-entry-point WGSL module specialized for `spec`.
    ///
    /// Panics if the entry point or any override target/identifier is missing,
    /// so shader refactors cannot silently disable pruning.
    pub(super) fn emit(&self, spec: &Spec<'_>) -> String {
        let root = *self
            .entry_points
            .get(&(spec.stage, spec.entry_point.to_owned()))
            .unwrap_or_else(|| {
                panic!(
                    "WGSL entry point {:?} '{}' not found",
                    spec.stage, spec.entry_point
                )
            });

        let prefix_idents: HashSet<String> = collect_idents(spec.prefix).into_iter().collect();
        for &(global, _) in spec.globals {
            assert!(
                prefix_idents.contains(global) || self.by_name.contains_key(global),
                "WGSL global override '{global}' not declared for entry point '{}'",
                spec.entry_point
            );
            assert!(
                self.items
                    .iter()
                    .any(|it| it.idents.iter().any(|id| id == global)),
                "WGSL global override '{global}' is not referenced in shader source for entry point '{}'",
                spec.entry_point
            );
        }
        let validate_fn_overrides = |fn_name: &str, params: &[&str]| {
            let indices = self.by_name.get(fn_name).unwrap_or_else(|| {
                panic!(
                    "WGSL override function '{fn_name}' not found for entry point '{}'",
                    spec.entry_point
                )
            });
            for &param in params {
                let found = indices.iter().any(|&i| {
                    matches!(self.items[i].kind, Kind::Fn { .. })
                        && self.items[i].idents.iter().any(|id| id == param)
                });
                assert!(
                    found,
                    "WGSL override identifier '{param}' not found in function '{fn_name}' for entry point '{}'",
                    spec.entry_point
                );
            }
        };
        for &(fn_name, bools) in spec.fn_bools {
            let names: Vec<&str> = bools.iter().map(|&(k, _)| k).collect();
            validate_fn_overrides(fn_name, &names);
        }
        for &(fn_name, u32s) in spec.fn_u32s {
            let names: Vec<&str> = u32s.iter().map(|&(k, _)| k).collect();
            validate_fn_overrides(fn_name, &names);
        }

        let mut specialized: HashMap<usize, (String, Vec<String>)> = HashMap::new();
        let mut keep = vec![false; self.items.len()];
        let mut visited_fns: HashSet<&str> = HashSet::new();
        let mut stack = vec![root];

        for (i, item) in self.items.iter().enumerate() {
            if matches!(item.kind, Kind::Header) {
                keep[i] = true;
            }
        }

        while let Some(idx) = stack.pop() {
            if keep[idx] {
                continue;
            }
            keep[idx] = true;

            let idents: &[String] = match &self.items[idx].kind {
                Kind::Fn { name, .. } => {
                    visited_fns.insert(name.as_str());
                    let fn_bools = spec
                        .fn_bools
                        .iter()
                        .find(|(n, _)| *n == name.as_str())
                        .map_or(&[][..], |(_, b)| *b);
                    let fn_u32s = spec
                        .fn_u32s
                        .iter()
                        .find(|(n, _)| *n == name.as_str())
                        .map_or(&[][..], |(_, u)| *u);
                    if !spec.globals.is_empty() || !fn_bools.is_empty() || !fn_u32s.is_empty() {
                        let env = Env {
                            globals: spec.globals,
                            locals: fn_bools,
                            u32s: fn_u32s,
                        };
                        let pruned = prune_function(&self.items[idx].source, &env);
                        if pruned.len() != self.items[idx].source.len() {
                            let ids = collect_idents(&pruned);
                            let entry = specialized.entry(idx).or_insert((pruned, ids));
                            &entry.1
                        } else {
                            &self.items[idx].idents
                        }
                    } else {
                        &self.items[idx].idents
                    }
                }
                _ => &self.items[idx].idents,
            };

            for ident in idents {
                if let Some(targets) = self.by_name.get(ident) {
                    for &target in targets {
                        if !keep[target] {
                            stack.push(target);
                        }
                    }
                }
            }
        }

        for &(fn_name, _) in spec.fn_bools {
            assert!(
                visited_fns.contains(fn_name),
                "WGSL bool override target '{fn_name}' is unreachable from entry point '{}'",
                spec.entry_point
            );
        }
        for &(fn_name, _) in spec.fn_u32s {
            assert!(
                visited_fns.contains(fn_name),
                "WGSL u32 override target '{fn_name}' is unreachable from entry point '{}'",
                spec.entry_point
            );
        }

        let mut capacity = spec.prefix.len() + 64;
        for (i, item) in self.items.iter().enumerate() {
            if keep[i] {
                capacity += specialized
                    .get(&i)
                    .map_or(item.source.len(), |(s, _)| s.len())
                    + 1;
            }
        }
        let mut out = String::with_capacity(capacity);
        out.push_str(spec.prefix);
        if !spec.prefix.is_empty() && !spec.prefix.ends_with('\n') {
            out.push('\n');
        }
        for (i, item) in self.items.iter().enumerate() {
            if !keep[i] {
                continue;
            }
            if let Some((pruned, _)) = specialized.get(&i) {
                out.push_str(pruned);
            } else {
                out.push_str(&item.source);
            }
            out.push('\n');
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Env<'a> {
    globals: &'a [(&'a str, bool)],
    locals: &'a [(&'a str, bool)],
    u32s: &'a [(&'a str, u32)],
}

impl Env<'_> {
    fn get_bool(&self, name: &str) -> Option<bool> {
        for &(k, v) in self.locals {
            if k == name {
                return Some(v);
            }
        }
        for &(k, v) in self.globals {
            if k == name {
                return Some(v);
            }
        }
        None
    }

    fn get_u32(&self, name: &str) -> Option<u32> {
        for &(k, v) in self.u32s {
            if k == name {
                return Some(v);
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tri {
    True,
    False,
    Unknown,
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn skip_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
    let n = bytes.len();
    while i < n {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
        } else if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
        } else if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1u32;
            while i + 1 < n && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else {
            break;
        }
    }
    i
}

fn read_ident(bytes: &[u8], i: usize) -> Option<(&str, usize)> {
    if i >= bytes.len() || !is_ident_start(bytes[i]) {
        return None;
    }
    let mut j = i + 1;
    while j < bytes.len() && is_ident_cont(bytes[j]) {
        j += 1;
    }
    std::str::from_utf8(&bytes[i..j]).ok().map(|s| (s, j))
}

fn skip_balanced(bytes: &[u8], open_pos: usize, open: u8, close: u8) -> usize {
    let mut i = open_pos + 1;
    let mut depth = 1u32;
    let n = bytes.len();
    while i < n && depth > 0 {
        i = skip_ws_and_comments(bytes, i);
        if i >= n {
            break;
        }
        if bytes[i] == open {
            depth += 1;
            i += 1;
        } else if bytes[i] == close {
            depth -= 1;
            i += 1;
        } else {
            i += 1;
        }
    }
    i
}

fn skip_angle_template(bytes: &[u8], open_pos: usize) -> usize {
    let mut i = open_pos + 1;
    let mut depth = 1u32;
    let n = bytes.len();
    while i < n && depth > 0 {
        i = skip_ws_and_comments(bytes, i);
        if i >= n {
            break;
        }
        if bytes[i] == b'<' {
            depth += 1;
            i += 1;
        } else if bytes[i] == b'>' {
            depth -= 1;
            i += 1;
        } else {
            i += 1;
        }
    }
    i
}

fn skip_to_semicolon(bytes: &[u8], mut i: usize) -> usize {
    let mut paren = 0u32;
    let mut brace = 0u32;
    let mut bracket = 0u32;
    let n = bytes.len();
    while i < n {
        i = skip_ws_and_comments(bytes, i);
        if i >= n {
            break;
        }
        match bytes[i] {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'{' => brace += 1,
            b'}' => brace = brace.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b';' if paren == 0 && brace == 0 && bracket == 0 => return i + 1,
            _ => {}
        }
        i += 1;
    }
    i
}

fn split_items(src: &str) -> Vec<Item> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut items = Vec::new();
    let mut i = 0;
    while i < n {
        i = skip_ws_and_comments(bytes, i);
        if i >= n {
            break;
        }
        let start = i;
        let mut stage: Option<Stage> = None;

        // Parse any leading attributes: @ident or @ident(...)
        while i < n && bytes[i] == b'@' {
            i += 1;
            if let Some((attr, next)) = read_ident(bytes, i) {
                match attr {
                    "vertex" => stage = Some(Stage::Vertex),
                    "fragment" => stage = Some(Stage::Fragment),
                    "compute" => stage = Some(Stage::Compute),
                    _ => {}
                }
                i = skip_ws_and_comments(bytes, next);
                if i < n && bytes[i] == b'(' {
                    i = skip_ws_and_comments(bytes, skip_balanced(bytes, i, b'(', b')'));
                }
            } else {
                break;
            }
        }

        let Some((kw, after_kw)) = read_ident(bytes, i) else {
            i += 1;
            continue;
        };
        i = skip_ws_and_comments(bytes, after_kw);

        let (kind, end) = match kw {
            "fn" => {
                let (name, after_name) = read_ident(bytes, i).expect("WGSL fn name");
                let mut j = after_name;
                // Find the opening '{' of the function body (outside parens).
                let mut paren = 0u32;
                while j < n {
                    j = skip_ws_and_comments(bytes, j);
                    if j >= n {
                        break;
                    }
                    match bytes[j] {
                        b'(' => {
                            paren += 1;
                            j += 1;
                        }
                        b')' => {
                            paren = paren.saturating_sub(1);
                            j += 1;
                        }
                        b'{' if paren == 0 => break,
                        _ => j += 1,
                    }
                }
                let end = skip_balanced(bytes, j, b'{', b'}');
                (
                    Kind::Fn {
                        name: name.to_owned(),
                        stage,
                    },
                    end,
                )
            }
            "struct" => {
                let (name, after_name) = read_ident(bytes, i).expect("WGSL struct name");
                let mut j = skip_ws_and_comments(bytes, after_name);
                while j < n && bytes[j] != b'{' {
                    j += 1;
                }
                let mut end = skip_balanced(bytes, j, b'{', b'}');
                let after = skip_ws_and_comments(bytes, end);
                if after < n && bytes[after] == b';' {
                    end = after + 1;
                }
                (Kind::Decl { name: name.to_owned() }, end)
            }
            "const" | "override" | "var" | "alias" => {
                if i < n && bytes[i] == b'<' {
                    i = skip_ws_and_comments(bytes, skip_angle_template(bytes, i));
                }
                let (name, after_name) = read_ident(bytes, i).expect("WGSL decl name");
                let end = skip_to_semicolon(bytes, after_name);
                (Kind::Decl { name: name.to_owned() }, end)
            }
            "enable" | "diagnostic" | "requires" => {
                let end = skip_to_semicolon(bytes, i);
                (Kind::Header, end)
            }
            _ => {
                let end = skip_to_semicolon(bytes, i);
                (Kind::Header, end)
            }
        };

        let source = src[start..end].to_owned();
        let idents = collect_idents(&source);
        items.push(Item {
            kind,
            source,
            idents,
        });
        i = end;
    }
    items
}

fn collect_idents(src: &str) -> Vec<String> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut set = HashSet::new();
    let mut i = 0;
    while i < n {
        i = skip_ws_and_comments(bytes, i);
        if i >= n {
            break;
        }
        if let Some((ident, next)) = read_ident(bytes, i) {
            set.insert(ident.to_owned());
            i = next;
        } else {
            i += 1;
        }
    }
    set.into_iter().collect()
}

fn prune_function(src: &str, env: &Env<'_>) -> String {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut j = 0;
    let mut paren = 0u32;
    while j < n {
        j = skip_ws_and_comments(bytes, j);
        if j >= n {
            break;
        }
        match bytes[j] {
            b'(' => {
                paren += 1;
                j += 1;
            }
            b')' => {
                paren = paren.saturating_sub(1);
                j += 1;
            }
            b'{' if paren == 0 => break,
            _ => j += 1,
        }
    }
    if j >= n || bytes[j] != b'{' {
        return src.to_owned();
    }
    let body_end = skip_balanced(bytes, j, b'{', b'}');
    let mut out = String::with_capacity(src.len());
    out.push_str(&src[..j]);
    out.push('{');
    prune_block(&src[j + 1..body_end - 1], env, &mut out);
    out.push('}');
    out.push_str(&src[body_end..]);
    out
}

/// Returns `true` if `block_inner` unconditionally terminates with a top-level `return`.
fn ends_with_top_return(block_inner: &str) -> bool {
    let bytes = block_inner.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut last_kw: Option<&str> = None;
    while i < n {
        i = skip_ws_and_comments(bytes, i);
        if i >= n {
            break;
        }
        if bytes[i] == b'{' {
            i = skip_balanced(bytes, i, b'{', b'}');
            last_kw = None;
            continue;
        }
        if let Some((kw, next)) = read_ident(bytes, i) {
            match kw {
                "return" => {
                    last_kw = Some("return");
                    i = skip_to_semicolon(bytes, next);
                }
                "else" => {
                    last_kw = None;
                    i = next;
                }
                "if" | "for" | "while" | "switch" | "loop" => {
                    last_kw = None;
                    let mut j = next;
                    let mut paren = 0u32;
                    while j < n {
                        j = skip_ws_and_comments(bytes, j);
                        if j >= n {
                            break;
                        }
                        match bytes[j] {
                            b'(' => {
                                paren += 1;
                                j += 1;
                            }
                            b')' => {
                                paren = paren.saturating_sub(1);
                                j += 1;
                            }
                            b'{' if paren == 0 => {
                                j = skip_balanced(bytes, j, b'{', b'}');
                                break;
                            }
                            _ => j += 1,
                        }
                    }
                    i = j;
                }
                _ => {
                    last_kw = None;
                    i = skip_to_semicolon(bytes, next);
                }
            }
        } else {
            i += 1;
        }
    }
    last_kw == Some("return")
}

fn prune_block(src: &str, env: &Env<'_>, out: &mut String) {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    let mut copy_from = 0;

    while i < n {
        let ws_end = skip_ws_and_comments(bytes, i);
        if ws_end >= n {
            break;
        }
        i = ws_end;

        if bytes[i] == b'{' {
            out.push_str(&src[copy_from..i + 1]);
            let end = skip_balanced(bytes, i, b'{', b'}');
            prune_block(&src[i + 1..end - 1], env, out);
            out.push('}');
            i = end;
            copy_from = i;
            continue;
        }

        if let Some((kw, after_kw)) = read_ident(bytes, i) {
            if kw == "if" {
                // Parse the full `if ... { ... } (else if ... { ... })* (else { ... })?` chain.
                let chain_start = i;
                let mut arms: Vec<(Option<&str>, &str)> = Vec::new();
                let mut cur = after_kw;
                loop {
                    let cond_start = cur;
                    let mut j = cur;
                    let mut paren = 0u32;
                    while j < n {
                        j = skip_ws_and_comments(bytes, j);
                        if j >= n {
                            break;
                        }
                        match bytes[j] {
                            b'(' => {
                                paren += 1;
                                j += 1;
                            }
                            b')' => {
                                paren = paren.saturating_sub(1);
                                j += 1;
                            }
                            b'{' if paren == 0 => break,
                            _ => j += 1,
                        }
                    }
                    if j >= n || bytes[j] != b'{' {
                        break;
                    }
                    let cond = src[cond_start..j].trim();
                    let block_end = skip_balanced(bytes, j, b'{', b'}');
                    arms.push((Some(cond), &src[j + 1..block_end - 1]));

                    let after_arm = skip_ws_and_comments(bytes, block_end);
                    if let Some(("else", after_else)) = read_ident(bytes, after_arm) {
                        let next_tok = skip_ws_and_comments(bytes, after_else);
                        if let Some(("if", after_elif)) = read_ident(bytes, next_tok) {
                            cur = after_elif;
                            continue;
                        } else if next_tok < n && bytes[next_tok] == b'{' {
                            let else_end = skip_balanced(bytes, next_tok, b'{', b'}');
                            arms.push((None, &src[next_tok + 1..else_end - 1]));
                            cur = else_end;
                            break;
                        }
                    }
                    cur = block_end;
                    break;
                }

                // Evaluate arms to see if anything simplifies.
                let mut any_const = false;
                let mut kept: Vec<(Option<&str>, &str)> = Vec::new();
                let mut always_taken = false;
                for (cond, body) in &arms {
                    match cond {
                        Some(c) => match eval_bool(c, env) {
                            Tri::False => {
                                any_const = true;
                            }
                            Tri::True => {
                                any_const = true;
                                kept.push((None, body));
                                always_taken = true;
                                break;
                            }
                            Tri::Unknown => {
                                kept.push((Some(c), body));
                            }
                        },
                        None => {
                            kept.push((None, body));
                        }
                    }
                }

                out.push_str(&src[copy_from..chain_start]);
                if any_const {
                    if kept.is_empty() {
                        // Entire `if` chain is dead.
                    } else if kept.len() == 1 && kept[0].0.is_none() {
                        // Unconditionally taken branch.
                        let mut inner = String::new();
                        prune_block(kept[0].1, env, &mut inner);
                        let returns = always_taken && ends_with_top_return(&inner);
                        out.push('{');
                        out.push_str(&inner);
                        out.push('}');
                        if returns {
                            // Remaining statements in this block are dead.
                            return;
                        }
                    } else {
                        for (idx, (cond, body)) in kept.iter().enumerate() {
                            if idx > 0 {
                                out.push_str(" else ");
                            }
                            if let Some(c) = cond {
                                out.push_str("if ");
                                out.push_str(c);
                                out.push(' ');
                            }
                            out.push('{');
                            prune_block(body, env, out);
                            out.push('}');
                        }
                    }
                } else {
                    // Emit original chain while still recursing into each arm's body.
                    for (idx, (cond, body)) in arms.iter().enumerate() {
                        if idx > 0 {
                            out.push_str(" else ");
                        }
                        if let Some(c) = cond {
                            out.push_str("if ");
                            out.push_str(c);
                            out.push(' ');
                        }
                        out.push('{');
                        prune_block(body, env, out);
                        out.push('}');
                    }
                }

                i = cur;
                copy_from = i;
                continue;
            }
            i = after_kw;
        } else {
            i += 1;
        }
    }

    out.push_str(&src[copy_from..]);
}

/// Evaluate a WGSL boolean condition with 3-valued logic (`True`/`False`/`Unknown`).
fn eval_bool(expr: &str, env: &Env<'_>) -> Tri {
    let s = strip_outer_parens(expr.trim());
    if s.is_empty() {
        return Tri::Unknown;
    }

    // Lowest precedence: `||`
    if let Some(parts) = split_top_op(s, b'|') {
        let mut saw_unknown = false;
        for part in parts {
            match eval_bool(part, env) {
                Tri::True => return Tri::True,
                Tri::Unknown => saw_unknown = true,
                Tri::False => {}
            }
        }
        return if saw_unknown { Tri::Unknown } else { Tri::False };
    }

    // Next precedence: `&&`
    if let Some(parts) = split_top_op(s, b'&') {
        let mut saw_unknown = false;
        for part in parts {
            match eval_bool(part, env) {
                Tri::False => return Tri::False,
                Tri::Unknown => saw_unknown = true,
                Tri::True => {}
            }
        }
        return if saw_unknown { Tri::Unknown } else { Tri::True };
    }

    // Unary `!` only when it negates the entire expression (not `!a == b`).
    if let Some(rest) = s.strip_prefix('!') {
        let rest = rest.trim();
        if is_single_atom(rest) {
            return match eval_bool(rest, env) {
                Tri::True => Tri::False,
                Tri::False => Tri::True,
                Tri::Unknown => Tri::Unknown,
            };
        }
    }

    // Simple equality / inequality against known u32 constants (`id==26u`, `id!=26u`).
    if let Some((lhs, op, rhs)) = split_eq_op(s)
        && let (Some(a), Some(b)) = (eval_u32(lhs, env), eval_u32(rhs, env))
    {
        let eq = a == b;
        return if if op { eq } else { !eq } {
            Tri::True
        } else {
            Tri::False
        };
    }

    match s {
        "true" => Tri::True,
        "false" => Tri::False,
        _ => env
            .get_bool(s)
            .map_or(Tri::Unknown, |b| if b { Tri::True } else { Tri::False }),
    }
}

fn eval_u32(expr: &str, env: &Env<'_>) -> Option<u32> {
    let s = strip_outer_parens(expr.trim());
    if let Some(digits) = s.strip_suffix('u')
        && let Ok(v) = digits.parse::<u32>()
    {
        return Some(v);
    }
    if let Ok(v) = s.parse::<u32>() {
        return Some(v);
    }
    env.get_u32(s)
}

fn strip_outer_parens(mut s: &str) -> &str {
    loop {
        let bytes = s.as_bytes();
        if bytes.len() >= 2 && bytes[0] == b'(' && bytes[bytes.len() - 1] == b')' {
            let end = skip_balanced(bytes, 0, b'(', b')');
            if end == bytes.len() {
                s = s[1..bytes.len() - 1].trim();
                continue;
            }
        }
        return s;
    }
}

fn is_single_atom(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    if bytes[0] == b'(' {
        return skip_balanced(bytes, 0, b'(', b')') == bytes.len();
    }
    if bytes[0] == b'!' {
        return is_single_atom(s[1..].trim());
    }
    matches!(read_ident(bytes, 0), Some((_, end)) if end == bytes.len())
}

fn split_top_op(s: &str, op: u8) -> Option<Vec<&str>> {
    let bytes = s.as_bytes();
    let n = bytes.len();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut paren = 0u32;
    let mut bracket = 0u32;
    let mut i = 0;
    while i < n {
        match bytes[i] {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            c if c == op && i + 1 < n && bytes[i + 1] == op && paren == 0 && bracket == 0 => {
                parts.push(&s[start..i]);
                i += 2;
                start = i;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    if parts.is_empty() {
        None
    } else {
        parts.push(&s[start..]);
        Some(parts)
    }
}

fn split_eq_op(s: &str) -> Option<(&str, bool, &str)> {
    let bytes = s.as_bytes();
    let n = bytes.len();
    let mut paren = 0u32;
    let mut i = 0;
    while i + 1 < n {
        match bytes[i] {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'=' if bytes[i + 1] == b'=' && paren == 0 => {
                return Some((s[..i].trim(), true, s[i + 2..].trim()));
            }
            b'!' if bytes[i + 1] == b'=' && paren == 0 => {
                return Some((s[..i].trim(), false, s[i + 2..].trim()));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prunes_unreachable_functions_and_dead_constant_branches() {
        let src = r#"
struct Kept { x: f32 }
struct Dropped { y: f32 }
fn dead_helper() -> f32 { return 1.0; }
fn live_helper(k: Kept) -> f32 { return k.x; }
@vertex fn unused_vs() -> @builtin(position) vec4f { return vec4f(0.0); }
@fragment fn entry() -> @location(0) vec4f {
    if !CORE_ONLY {
        let z = dead_helper();
        return vec4f(z);
    }
    if MADE_LIGHTS && true {
        return vec4f(dead_helper());
    }
    let k = Kept(1.0);
    return vec4f(live_helper(k));
}
"#;
        let lib = Library::parse(src);
        let emitted = lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: "entry",
            globals: &[("CORE_ONLY", true), ("MADE_LIGHTS", false)],
            fn_bools: &[],
            fn_u32s: &[],
            prefix: "const CORE_ONLY:bool=true;\nconst MADE_LIGHTS:bool=false;",
        });
        assert!(emitted.contains("struct Kept"));
        assert!(emitted.contains("fn live_helper"));
        assert!(emitted.contains("@fragment fn entry"));
        assert!(!emitted.contains("struct Dropped"));
        assert!(!emitted.contains("dead_helper"));
        assert!(!emitted.contains("unused_vs"));
    }

    #[test]
    fn trims_code_after_promoted_unconditional_return() {
        let src = r#"
fn expensive() -> f32 { return 2.0; }
fn cheap() -> f32 { return 1.0; }
fn surface(streets: bool) -> f32 {
    if !streets {
        return cheap();
    }
    return expensive();
}
@fragment fn open() -> @location(0) vec4f { return vec4f(surface(false)); }
"#;
        let lib = Library::parse(src);
        let emitted = lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: "open",
            globals: &[],
            fn_bools: &[("surface", &[("streets", false)])],
            fn_u32s: &[],
            prefix: "",
        });
        assert!(emitted.contains("fn cheap"));
        assert!(!emitted.contains("fn expensive"));
    }

    #[test]
    fn evaluates_u32_constant_guard_and_prunes_trailing_branches() {
        let src = r#"
fn glass() -> f32 { return 1.0; }
fn walnut() -> f32 { return 2.0; }
fn worked(id: u32) -> f32 {
    if id==26u {
        return glass();
    }
    return walnut();
}
@fragment fn opt() -> @location(0) vec4f { return vec4f(worked(26u)); }
"#;
        let lib = Library::parse(src);
        let emitted = lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: "opt",
            globals: &[],
            fn_bools: &[],
            fn_u32s: &[("worked", &[("id", 26)])],
            prefix: "",
        });
        assert!(emitted.contains("fn glass"));
        assert!(!emitted.contains("fn walnut"));
    }

    #[test]
    #[should_panic(expected = "not found")]
    fn panics_on_missing_entry_point() {
        let lib = Library::parse("@fragment fn entry() -> @location(0) vec4f { return vec4f(0.0); }");
        let _ = lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: "does_not_exist",
            globals: &[],
            fn_bools: &[],
            fn_u32s: &[],
            prefix: "",
        });
    }

    #[test]
    #[should_panic(expected = "override identifier")]
    fn panics_on_missing_override_parameter() {
        let lib = Library::parse(
            "fn f(flag: bool) -> f32 { if flag { return 1.0; } return 0.0; }\n\
             @fragment fn entry() -> @location(0) vec4f { return vec4f(f(true)); }",
        );
        let _ = lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: "entry",
            globals: &[],
            fn_bools: &[("f", &[("renamed_flag", true)])],
            fn_u32s: &[],
            prefix: "",
        });
    }

    #[test]
    #[should_panic(expected = "unreachable")]
    fn panics_on_unreachable_override_function() {
        let lib = Library::parse(
            "fn dead(flag: bool) -> f32 { if flag { return 1.0; } return 0.0; }\n\
             @fragment fn entry() -> @location(0) vec4f { return vec4f(0.0); }",
        );
        let _ = lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: "entry",
            globals: &[],
            fn_bools: &[("dead", &[("flag", true)])],
            fn_u32s: &[],
            prefix: "",
        });
    }

    #[test]
    #[should_panic(expected = "not referenced")]
    fn panics_on_unused_global_override() {
        let lib = Library::parse("@fragment fn entry() -> @location(0) vec4f { return vec4f(0.0); }");
        let _ = lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: "entry",
            globals: &[("NO_SUCH_GLOBAL", true)],
            fn_bools: &[],
            fn_u32s: &[],
            prefix: "const NO_SUCH_GLOBAL:bool=true;",
        });
    }
}
