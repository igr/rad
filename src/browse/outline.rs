//! Structural outline from Tree-sitter syntax trees (works without a language server).

use std::ops::Range;

use tree_sitter::{Node, Parser};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Class,
    Interface,
    Enum,
    Record,
    Object,
    Annotation,
    Constructor,
    Method,
    Function,
    Field,
    Property,
    EnumConstant,
    TypeAlias,
    /// A key in YAML, JSON or TOML.
    Key,
    /// A YAML list item.
    Item,
    /// A TOML table or array of tables (the name has the brackets).
    Table,
    /// A Markdown heading of level 1 to 6.
    Heading(u8),
    Module,
    Struct,
    Trait,
    Impl,
    /// A Rust function.
    Fn,
    Const,
    Static,
    Type,
    Macro,
    Variant,
    ShellFunction,
}

impl SymbolKind {
    pub fn label(self) -> &'static str {
        match self {
            SymbolKind::Class => "class",
            SymbolKind::Interface => "interface",
            SymbolKind::Enum => "enum",
            SymbolKind::Record => "record",
            SymbolKind::Object => "object",
            SymbolKind::Annotation => "annotation",
            SymbolKind::Constructor => "constructor",
            SymbolKind::Method => "method",
            SymbolKind::Function => "fun",
            SymbolKind::Field => "field",
            SymbolKind::Property => "property",
            SymbolKind::EnumConstant => "constant",
            SymbolKind::TypeAlias => "typealias",
            SymbolKind::Key | SymbolKind::Table => "",
            SymbolKind::Item => "-",
            SymbolKind::Heading(level) => {
                ["#", "##", "###", "####", "#####", "######"][usize::from(level.clamp(1, 6)) - 1]
            }
            SymbolKind::Module => "mod",
            SymbolKind::Struct => "struct",
            SymbolKind::Trait => "trait",
            SymbolKind::Impl => "impl",
            SymbolKind::Fn => "fn",
            SymbolKind::Const => "const",
            SymbolKind::Static => "static",
            SymbolKind::Type => "type",
            SymbolKind::Macro => "macro",
            SymbolKind::Variant => "variant",
            SymbolKind::ShellFunction => "function",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub name: String,
    pub kind: SymbolKind,
    pub detail: String,
    /// Whole declaration (byte offsets).
    pub range: Range<usize>,
    /// The declared name (byte offsets).
    pub selection: Range<usize>,
    pub children: Vec<OutlineItem>,
}

/// One line of the outline: an item at its depth, without its children.
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineRow {
    pub depth: usize,
    pub kind: SymbolKind,
    pub name: String,
    pub detail: String,
    /// The declared name (byte offsets).
    pub selection: Range<usize>,
}

impl OutlineItem {
    /// Depth-first rows.
    pub fn flatten(items: &[OutlineItem]) -> Vec<OutlineRow> {
        fn go(items: &[OutlineItem], depth: usize, out: &mut Vec<OutlineRow>) {
            for i in items {
                out.push(OutlineRow {
                    depth,
                    kind: i.kind,
                    name: i.name.clone(),
                    detail: i.detail.clone(),
                    selection: i.selection.clone(),
                });
                go(&i.children, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        go(items, 0, &mut out);
        out
    }
}

pub fn supports(language: &str) -> bool {
    matches!(
        language,
        "java" | "kotlin" | "rust" | "yaml" | "json" | "toml" | "markdown" | "bash"
    )
}

pub fn outline(language: &str, text: &str) -> Option<Vec<OutlineItem>> {
    let mut parser = Parser::new();
    match language {
        "java" => parser
            .set_language(&tree_sitter_java::LANGUAGE.into())
            .ok()?,
        "kotlin" => parser
            .set_language(&tree_sitter_kotlin_sg::LANGUAGE.into())
            .ok()?,
        "rust" => parser
            .set_language(&tree_sitter_rust::LANGUAGE.into())
            .ok()?,
        "yaml" => parser
            .set_language(&tree_sitter_yaml::LANGUAGE.into())
            .ok()?,
        "json" => parser
            .set_language(&tree_sitter_json::LANGUAGE.into())
            .ok()?,
        "toml" => parser
            .set_language(&tree_sitter_toml_ng::LANGUAGE.into())
            .ok()?,
        "markdown" => parser.set_language(&tree_sitter_md::LANGUAGE.into()).ok()?,
        "bash" => parser
            .set_language(&tree_sitter_bash::LANGUAGE.into())
            .ok()?,
        _ => return None,
    }
    let tree = parser.parse(text, None)?;
    let mut items = Vec::new();
    let root = tree.root_node();
    match language {
        "java" => java_children(root, text, &mut items),
        "kotlin" => kotlin_children(root, text, &mut items),
        "rust" => rust_items(root, text, &mut items),
        "yaml" => yaml_items(root, text, &mut items),
        "json" => json_items(root, text, &mut items),
        "toml" => toml_items(root, text, &mut items),
        "markdown" => markdown_items(root, text, &mut items),
        _ => bash_items(root, text, &mut items),
    }
    Some(items)
}

fn named_children(node: Node) -> Vec<Node> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

/// An item whose name is given as text (data keys, list items, headings).
fn named(
    name: String,
    decl: Node,
    selection: Node,
    kind: SymbolKind,
    detail: String,
) -> OutlineItem {
    OutlineItem {
        name,
        kind,
        detail,
        range: decl.byte_range(),
        selection: selection.byte_range(),
        children: Vec::new(),
    }
}

/// A quoted key or string without its quotes.
fn unquote(s: &str) -> String {
    let s = s.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

// ---- YAML: keys as a tree; the value of a leaf key is its detail.

fn yaml_items(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    for child in named_children(node) {
        match child.kind() {
            "block_mapping_pair" | "flow_pair" => out.push(yaml_pair(child, text)),
            "block_sequence_item" => out.push(yaml_list_item(child, text)),
            "comment" => {}
            _ => yaml_items(child, text, out),
        }
    }
}

/// A block mapping or sequence (children), as opposed to a scalar or flow value (a detail).
fn yaml_block(value: Node) -> bool {
    value.kind() == "block_node"
        && named_children(value)
            .iter()
            .any(|c| matches!(c.kind(), "block_mapping" | "block_sequence"))
}

fn yaml_pair(pair: Node, text: &str) -> OutlineItem {
    let key = pair.child_by_field_name("key");
    let value = pair.child_by_field_name("value");
    let name = key.map(|k| unquote(text_of(k, text))).unwrap_or_default();
    let mut it = named(
        name,
        pair,
        key.unwrap_or(pair),
        SymbolKind::Key,
        String::new(),
    );
    match value {
        Some(v) if yaml_block(v) => yaml_items(v, text, &mut it.children),
        Some(v) => it.detail = one_line(text_of(v, text)),
        None => {}
    }
    it
}

/// `- …`: a scalar shows its text; a mapping shows its first `key: value` and lists the rest.
fn yaml_list_item(entry: Node, text: &str) -> OutlineItem {
    let dash = entry.child(0).unwrap_or(entry);
    let mut it = named(String::new(), entry, dash, SymbolKind::Item, String::new());
    let Some(value) = named_children(entry)
        .into_iter()
        .find(|c| c.kind() != "comment")
    else {
        return it;
    };
    if !yaml_block(value) {
        it.name = one_line(text_of(value, text));
        return it;
    }
    yaml_items(value, text, &mut it.children);
    if let Some(first) = it.children.first()
        && first.kind == SymbolKind::Key
        && first.children.is_empty()
    {
        let first = it.children.remove(0);
        it.name = if first.detail.is_empty() {
            first.name
        } else {
            format!("{}: {}", first.name, first.detail)
        };
    }
    it
}

// ---- JSON: object keys as a tree; objects and arrays inside arrays show as `[i]`.

fn json_items(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    for child in named_children(node) {
        match child.kind() {
            "object" | "array" => json_members(child, text, out),
            _ => {}
        }
    }
}

fn json_members(container: Node, text: &str, out: &mut Vec<OutlineItem>) {
    let mut index = 0;
    for child in named_children(container) {
        match (container.kind(), child.kind()) {
            ("object", "pair") => {
                let key = child.child_by_field_name("key");
                let name = key.map(|k| unquote(text_of(k, text))).unwrap_or_default();
                let mut it = named(
                    name,
                    child,
                    key.unwrap_or(child),
                    SymbolKind::Key,
                    String::new(),
                );
                if let Some(v) = child.child_by_field_name("value") {
                    json_value(v, text, &mut it);
                }
                out.push(it);
            }
            ("array", "comment") | ("object", _) => {}
            ("array", kind) => {
                if matches!(kind, "object" | "array") {
                    let mut it = named(
                        format!("[{index}]"),
                        child,
                        child,
                        SymbolKind::Key,
                        String::new(),
                    );
                    json_members(child, text, &mut it.children);
                    out.push(it);
                }
                index += 1;
            }
            _ => {}
        }
    }
}

/// Objects and arrays that hold objects get children; other values are the detail.
fn json_value(value: Node, text: &str, it: &mut OutlineItem) {
    let nested = match value.kind() {
        "object" => true,
        "array" => named_children(value)
            .iter()
            .any(|c| matches!(c.kind(), "object" | "array")),
        _ => false,
    };
    if nested {
        json_members(value, text, &mut it.children);
    } else {
        it.detail = one_line(text_of(value, text));
    }
}

// ---- TOML: top-level keys, then tables with their keys.

fn toml_items(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    for child in named_children(node) {
        match child.kind() {
            "pair" => out.extend(toml_pair(child, text)),
            "table" | "table_array_element" => {
                let parts = named_children(child);
                let Some(key) = parts.first() else { continue };
                let (open, close) = if child.kind() == "table" {
                    ("[", "]")
                } else {
                    ("[[", "]]")
                };
                let name = format!("{open}{}{close}", one_line(text_of(*key, text)));
                let mut it = named(name, child, *key, SymbolKind::Table, String::new());
                for pair in parts.iter().skip(1).filter(|p| p.kind() == "pair") {
                    it.children.extend(toml_pair(*pair, text));
                }
                out.push(it);
            }
            _ => {}
        }
    }
}

fn toml_pair(pair: Node, text: &str) -> Option<OutlineItem> {
    let parts = named_children(pair);
    let key = *parts.first()?;
    let detail = parts
        .get(1)
        .map(|v| one_line(text_of(*v, text)))
        .unwrap_or_default();
    Some(named(
        one_line(text_of(key, text)),
        pair,
        key,
        SymbolKind::Key,
        detail,
    ))
}

// ---- Markdown: headings, each under the nearest heading of a lower level before it.

fn markdown_items(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    let mut headings = Vec::new();
    collect_headings(node, text, &mut headings);
    for h in headings {
        insert_heading(out, h);
    }
}

fn collect_headings(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    for child in named_children(node) {
        match child.kind() {
            "atx_heading" => {
                let parts = named_children(child);
                let level = parts
                    .iter()
                    .find_map(|p| {
                        p.kind()
                            .strip_prefix("atx_h")?
                            .strip_suffix("_marker")?
                            .parse()
                            .ok()
                    })
                    .unwrap_or(1);
                let content = parts.iter().find(|p| p.kind() == "inline");
                let name = content
                    .map(|c| one_line(text_of(*c, text).trim_end_matches(['#', ' ', '\t'])))
                    .unwrap_or_default();
                out.push(named(
                    name,
                    child,
                    content.copied().unwrap_or(child),
                    SymbolKind::Heading(level),
                    String::new(),
                ));
            }
            "setext_heading" => {
                let parts = named_children(child);
                let level = if parts.iter().any(|p| p.kind() == "setext_h2_underline") {
                    2
                } else {
                    1
                };
                let content = parts.iter().find(|p| p.kind() == "paragraph");
                let name = content
                    .map(|c| one_line(text_of(*c, text)))
                    .unwrap_or_default();
                out.push(named(
                    name,
                    child,
                    content.copied().unwrap_or(child),
                    SymbolKind::Heading(level),
                    String::new(),
                ));
            }
            _ => collect_headings(child, text, out),
        }
    }
}

fn heading_level(item: &OutlineItem) -> u8 {
    match item.kind {
        SymbolKind::Heading(level) => level,
        _ => 0,
    }
}

fn insert_heading(items: &mut Vec<OutlineItem>, heading: OutlineItem) {
    match items.last_mut() {
        Some(last) if heading_level(last) < heading_level(&heading) => {
            insert_heading(&mut last.children, heading)
        }
        _ => items.push(heading),
    }
}

// ---- Rust: modules, types, traits, impl blocks and functions.

fn rust_items(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    for child in named_children(node) {
        if let Some(it) = rust_item(child, text) {
            out.push(it);
        }
    }
}

fn rust_item(node: Node, text: &str) -> Option<OutlineItem> {
    let name = node.child_by_field_name("name");
    let detail_of = |field: &str, prefix: &str| {
        node.child_by_field_name(field)
            .map(|n| format!("{prefix}{}", one_line(text_of(n, text))))
            .unwrap_or_default()
    };
    let mut it = match node.kind() {
        "mod_item" => item(name?, node, SymbolKind::Module, String::new(), text),
        "struct_item" | "union_item" => item(name?, node, SymbolKind::Struct, String::new(), text),
        "enum_item" => item(name?, node, SymbolKind::Enum, String::new(), text),
        "trait_item" => item(name?, node, SymbolKind::Trait, String::new(), text),
        "function_item" | "function_signature_item" => {
            let ret = detail_of("return_type", " -> ");
            item(
                name?,
                node,
                SymbolKind::Fn,
                format!("{}{ret}", detail_of("parameters", "")),
                text,
            )
        }
        "const_item" => item(
            name?,
            node,
            SymbolKind::Const,
            detail_of("type", ": "),
            text,
        ),
        "static_item" => item(
            name?,
            node,
            SymbolKind::Static,
            detail_of("type", ": "),
            text,
        ),
        "type_item" | "associated_type" => item(name?, node, SymbolKind::Type, String::new(), text),
        "macro_definition" => item(name?, node, SymbolKind::Macro, String::new(), text),
        "field_declaration" => item(
            name?,
            node,
            SymbolKind::Field,
            detail_of("type", ": "),
            text,
        ),
        "enum_variant" => item(name?, node, SymbolKind::Variant, String::new(), text),
        "impl_item" => {
            let ty = node.child_by_field_name("type")?;
            let name = match node.child_by_field_name("trait") {
                Some(t) => format!(
                    "{} for {}",
                    one_line(text_of(t, text)),
                    one_line(text_of(ty, text))
                ),
                None => one_line(text_of(ty, text)),
            };
            named(name, node, ty, SymbolKind::Impl, String::new())
        }
        _ => return None,
    };
    // Members: module and impl/trait bodies, struct fields, enum variants.
    if let Some(body) = node.child_by_field_name("body")
        && matches!(
            body.kind(),
            "declaration_list" | "field_declaration_list" | "enum_variant_list"
        )
    {
        rust_items(body, text, &mut it.children);
    }
    Some(it)
}

// ---- Bash: function definitions (nested ones under their function).

fn bash_items(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    for child in named_children(node) {
        if child.kind() == "function_definition"
            && let Some(name) = child.child_by_field_name("name")
        {
            let mut it = item(name, child, SymbolKind::ShellFunction, String::new(), text);
            if let Some(body) = child.child_by_field_name("body") {
                bash_items(body, text, &mut it.children);
            }
            out.push(it);
        } else {
            bash_items(child, text, out);
        }
    }
}

fn text_of<'a>(node: Node, text: &'a str) -> &'a str {
    &text[node.byte_range()]
}

fn one_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        if c.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    if out.chars().count() > 80 {
        out = out.chars().take(79).collect::<String>() + "…";
    }
    out
}

fn item(name_node: Node, decl: Node, kind: SymbolKind, detail: String, text: &str) -> OutlineItem {
    OutlineItem {
        name: text_of(name_node, text).to_string(),
        kind,
        detail,
        range: decl.byte_range(),
        selection: name_node.byte_range(),
        children: Vec::new(),
    }
}

fn java_children(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        java_node(child, text, out);
    }
}

fn java_node(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    let type_kind = match node.kind() {
        "class_declaration" => Some(SymbolKind::Class),
        "interface_declaration" => Some(SymbolKind::Interface),
        "enum_declaration" => Some(SymbolKind::Enum),
        "record_declaration" => Some(SymbolKind::Record),
        "annotation_type_declaration" => Some(SymbolKind::Annotation),
        _ => None,
    };
    if let Some(kind) = type_kind {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let mut it = item(name, node, kind, String::new(), text);
        if let Some(body) = node.child_by_field_name("body") {
            java_children(body, text, &mut it.children);
        }
        out.push(it);
        return;
    }
    match node.kind() {
        "method_declaration" | "constructor_declaration" | "compact_constructor_declaration" => {
            let Some(name) = node.child_by_field_name("name") else {
                return;
            };
            let params = node
                .child_by_field_name("parameters")
                .map(|p| one_line(text_of(p, text)))
                .unwrap_or_default();
            let ret = node
                .child_by_field_name("type")
                .map(|t| format!(": {}", one_line(text_of(t, text))))
                .unwrap_or_default();
            let kind = if node.kind() == "method_declaration" {
                SymbolKind::Method
            } else {
                SymbolKind::Constructor
            };
            let mut it = item(name, node, kind, format!("{params}{ret}"), text);
            // Local and anonymous classes inside method bodies.
            if let Some(body) = node.child_by_field_name("body") {
                collect_nested_java_types(body, text, &mut it.children);
            }
            out.push(it);
        }
        "field_declaration" | "constant_declaration" => {
            let ty = node
                .child_by_field_name("type")
                .map(|t| one_line(text_of(t, text)))
                .unwrap_or_default();
            let mut cursor = node.walk();
            for d in node.children_by_field_name("declarator", &mut cursor) {
                if let Some(name) = d.child_by_field_name("name") {
                    out.push(item(name, node, SymbolKind::Field, format!(": {ty}"), text));
                }
            }
        }
        "enum_constant" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.push(item(
                    name,
                    node,
                    SymbolKind::EnumConstant,
                    String::new(),
                    text,
                ));
            }
        }
        "enum_body_declarations" | "class_body" | "interface_body" | "enum_body" => {
            java_children(node, text, out);
        }
        _ => {}
    }
}

fn collect_nested_java_types(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration" => java_node(child, text, out),
            _ => collect_nested_java_types(child, text, out),
        }
    }
}

fn first_child_of_kind<'a>(node: Node<'a>, kinds: &[&str]) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|c| kinds.contains(&c.kind()))
}

fn kotlin_children(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        kotlin_node(child, text, out);
    }
}

fn kotlin_node(node: Node, text: &str, out: &mut Vec<OutlineItem>) {
    match node.kind() {
        "class_declaration" | "object_declaration" | "companion_object" => {
            let decl_text = text_of(node, text);
            let head: String = decl_text.split('{').next().unwrap_or_default().to_string();
            let kind = match node.kind() {
                "object_declaration" | "companion_object" => SymbolKind::Object,
                _ if head.split_whitespace().any(|w| w == "interface") => SymbolKind::Interface,
                _ if head.split_whitespace().any(|w| w == "enum") => SymbolKind::Enum,
                _ if head.split_whitespace().any(|w| w == "annotation") => SymbolKind::Annotation,
                _ => SymbolKind::Class,
            };
            let name = first_child_of_kind(node, &["type_identifier", "simple_identifier"]);
            let mut it = match name {
                Some(n) => item(n, node, kind, String::new(), text),
                None => OutlineItem {
                    name: "companion object".into(),
                    kind,
                    detail: String::new(),
                    range: node.byte_range(),
                    selection: node.start_byte()..node.start_byte(),
                    children: Vec::new(),
                },
            };
            if let Some(ctor) = first_child_of_kind(node, &["primary_constructor"]) {
                it.detail = one_line(text_of(ctor, text));
            }
            if let Some(body) = first_child_of_kind(node, &["class_body", "enum_class_body"]) {
                kotlin_children(body, text, &mut it.children);
            }
            out.push(it);
        }
        "function_declaration" => {
            let Some(name) = first_child_of_kind(node, &["simple_identifier"]) else {
                return;
            };
            let receiver =
                first_child_of_kind(node, &["receiver_type"]).map(|r| one_line(text_of(r, text)));
            let params = first_child_of_kind(node, &["function_value_parameters"])
                .map(|p| one_line(text_of(p, text)))
                .unwrap_or_default();
            let detail = match receiver {
                Some(r) => format!("extension on {r} {params}"),
                None => params,
            };
            out.push(item(name, node, SymbolKind::Function, detail, text));
        }
        "secondary_constructor" => {
            let params = first_child_of_kind(node, &["function_value_parameters"])
                .map(|p| one_line(text_of(p, text)))
                .unwrap_or_default();
            out.push(OutlineItem {
                name: "constructor".into(),
                kind: SymbolKind::Constructor,
                detail: params,
                range: node.byte_range(),
                selection: node.start_byte()
                    ..node.start_byte() + "constructor".len().min(node.byte_range().len()),
                children: Vec::new(),
            });
        }
        "property_declaration" => {
            let var = first_child_of_kind(node, &["variable_declaration"]);
            let name = var.and_then(|v| first_child_of_kind(v, &["simple_identifier"]));
            if let Some(name) = name {
                out.push(item(name, node, SymbolKind::Property, String::new(), text));
            }
        }
        "enum_entry" => {
            if let Some(name) = first_child_of_kind(node, &["simple_identifier"]) {
                out.push(item(
                    name,
                    node,
                    SymbolKind::EnumConstant,
                    String::new(),
                    text,
                ));
            }
        }
        "type_alias" => {
            if let Some(name) = first_child_of_kind(node, &["type_identifier", "simple_identifier"])
            {
                out.push(item(name, node, SymbolKind::TypeAlias, String::new(), text));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[OutlineItem]) -> Vec<String> {
        OutlineItem::flatten(items)
            .into_iter()
            .map(|r| format!("{}{} {}", "  ".repeat(r.depth), r.kind.label(), r.name))
            .collect()
    }

    /// One line per item: indent, kind label, name and detail (empty parts left out).
    fn rows(items: &[OutlineItem]) -> String {
        OutlineItem::flatten(items)
            .into_iter()
            .map(|r| {
                let parts: Vec<&str> = [r.kind.label(), r.name.as_str(), r.detail.as_str()]
                    .into_iter()
                    .filter(|p| !p.is_empty())
                    .collect();
                format!("{}{}", "  ".repeat(r.depth), parts.join(" "))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn yaml_outline_shows_keys_values_and_list_items() {
        let src = "name: rad\njobs:\n  build:\n    steps:\n      - uses: actions/checkout@v4\n      - name: Build\n        run: cargo build\ntags: [a, b]\n\"quoted key\": 1\nlist:\n  - one\n  - two\n";
        assert_eq!(
            rows(&outline("yaml", src).unwrap()),
            "name rad\njobs\n  build\n    steps\n      - uses: actions/checkout@v4\n      - name: Build\n        run cargo build\ntags [a, b]\nquoted key 1\nlist\n  - one\n  - two"
        );
    }

    #[test]
    fn json_outline_shows_keys_and_object_items() {
        let src = r#"{"name": "rad", "deps": {"a": 1, "b": [1, 2]}, "list": [{"x": 1}, 2]}"#;
        assert_eq!(
            rows(&outline("json", src).unwrap()),
            "name \"rad\"\ndeps\n  a 1\n  b [1, 2]\nlist\n  [0]\n    x 1"
        );
    }

    #[test]
    fn toml_outline_shows_tables_and_their_keys() {
        let src = "name = \"rad\"\n\n[package]\nversion = \"1.0\"\n\n[dependencies.serde]\nfeatures = [\"derive\"]\n\n[[bin]]\nname = \"rad\"\npath = \"src/main.rs\"\n";
        assert_eq!(
            rows(&outline("toml", src).unwrap()),
            "name \"rad\"\n[package]\n  version \"1.0\"\n[dependencies.serde]\n  features [\"derive\"]\n[[bin]]\n  name \"rad\"\n  path \"src/main.rs\""
        );
    }

    #[test]
    fn markdown_outline_nests_headings_by_level() {
        let src = "# Title\n\nText.\n\n## Setup\n\n### Data locations\n\n## Usage ##\n\nOther\n=====\n\nSub\n---\n";
        assert_eq!(
            rows(&outline("markdown", src).unwrap()),
            "# Title\n  ## Setup\n    ### Data locations\n  ## Usage\n# Other\n  ## Sub"
        );
    }

    #[test]
    fn rust_outline_shows_items_and_their_members() {
        let src = "mod net {\n    pub fn connect() {}\n}\npub struct Point { x: i32, y: i32 }\nenum Shape { Circle, Square }\ntrait Draw { fn draw(&self); }\nimpl Draw for Point { fn draw(&self) {} }\nimpl Point {\n    const ORIGIN: i32 = 0;\n    fn new() -> Self { todo!() }\n}\nfn main() {}\nconst MAX: u32 = 1;\nstatic NAME: &str = \"rad\";\ntype Id = u64;\nmacro_rules! log { () => {} }\n";
        assert_eq!(
            rows(&outline("rust", src).unwrap()),
            "mod net\n  fn connect ()\nstruct Point\n  field x : i32\n  field y : i32\nenum Shape\n  variant Circle\n  variant Square\ntrait Draw\n  fn draw (&self)\nimpl Draw for Point\n  fn draw (&self)\nimpl Point\n  const ORIGIN : i32\n  fn new () -> Self\nfn main ()\nconst MAX : u32\nstatic NAME : &str\ntype Id\nmacro log"
        );
    }

    #[test]
    fn bash_outline_lists_functions() {
        let src = "#!/bin/bash\nsetup() { echo hi; }\nfunction build {\n  make\n}\nbuild\n";
        assert_eq!(
            rows(&outline("bash", src).unwrap()),
            "function setup\nfunction build"
        );
    }

    #[test]
    fn java_outline_preserves_nesting_and_member_kinds() {
        let src = "package p;\r\n\
            public class Outer<T> extends Base {\r\n\
              private int count, total;\r\n\
              static final String NAME = \"héllo 🚀\";\r\n\
              public Outer() {}\r\n\
              public String greet(String who, int n) { class Local {} return who; }\r\n\
              interface Callback { void done(); }\r\n\
              enum Mode { FAST, SLOW; void tune() {} }\r\n\
              record Point(int x, int y) { Point { } }\r\n\
            }\r\n";
        let items = outline("java", src).unwrap();
        assert_eq!(
            names(&items),
            [
                "class Outer",
                "  field count",
                "  field total",
                "  field NAME",
                "  constructor Outer",
                "  method greet",
                "    class Local",
                "  interface Callback",
                "    method done",
                "  enum Mode",
                "    constant FAST",
                "    constant SLOW",
                "    method tune",
                "  record Point",
                "    constructor Point",
            ]
        );
        let greet = &items[0].children[4];
        assert_eq!(greet.detail, "(String who, int n): String");
        assert_eq!(&src[greet.selection.clone()], "greet");
    }

    #[test]
    fn kotlin_outline_covers_classes_objects_extensions_and_overloads() {
        let src = r#"package demo
class Greeter(val name: String) : Base() {
    constructor() : this("x")
    val size: Int = 3
    fun greet(times: Int): String = "hi"
    fun greet(): String = greet(1)
    companion object Factory { fun create() = Greeter("a") }
}
object Registry {
    const val MAX = 3
}
enum class Color { RED, GREEN }
fun String.shout(): String = uppercase()
typealias Name = String
"#;
        let items = outline("kotlin", src).unwrap();
        assert_eq!(
            names(&items),
            [
                "class Greeter",
                "  constructor constructor",
                "  property size",
                "  fun greet",
                "  fun greet",
                "  object Factory",
                "    fun create",
                "object Registry",
                "  property MAX",
                "enum Color",
                "  constant RED",
                "  constant GREEN",
                "fun shout",
                "typealias Name",
            ]
        );
        assert_eq!(items[0].children[2].detail, "(times: Int)");
        assert_eq!(items[0].children[3].detail, "()");
        assert_eq!(items[3].detail, "extension on String ()");
    }

    #[test]
    fn unsupported_language_has_no_outline() {
        assert!(outline("text", "x").is_none());
        assert!(!supports("text"));
    }
}
