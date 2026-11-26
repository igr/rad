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

impl OutlineItem {
    /// Depth-first list of (depth, item).
    pub fn flatten(items: &[OutlineItem]) -> Vec<(usize, &OutlineItem)> {
        fn go<'a>(items: &'a [OutlineItem], depth: usize, out: &mut Vec<(usize, &'a OutlineItem)>) {
            for i in items {
                out.push((depth, i));
                go(&i.children, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        go(items, 0, &mut out);
        out
    }
}

pub fn supports(language: &str) -> bool {
    matches!(language, "java" | "kotlin")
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
        _ => return None,
    }
    let tree = parser.parse(text, None)?;
    let mut items = Vec::new();
    let root = tree.root_node();
    match language {
        "java" => java_children(root, text, &mut items),
        _ => kotlin_children(root, text, &mut items),
    }
    Some(items)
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
            .map(|(d, i)| format!("{}{} {}", "  ".repeat(d), i.kind.label(), i.name))
            .collect()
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
        assert!(!supports("rust"));
    }
}
