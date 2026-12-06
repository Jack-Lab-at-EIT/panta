//! Pest 节点到数据文档的转换；构造后统一执行语义校验。

use std::collections::{BTreeMap, HashSet};

use pest::Parser as PestParser;
use pest::iterators::Pair;

use crate::diagnostic::push_diagnostic;
use crate::syntax::{MAX_DECLARATIONS, MAX_SOURCE_BYTES, PaParser, Rule, pest_diagnostic};
use crate::validation::{DocumentLocations, MessageLocations, normalize_locale, validate_document};
use crate::{
    Diagnostic, Diagnostics, Document, Kind, Message, Status, Translation, ValueType, Variable,
};

/// 解析并校验 language / theme / variables；FSM 文档应使用专用解析入口。
/// 语法、容量或语义错误返回诊断。
pub fn parse(source: &str) -> Result<Document, Diagnostics> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(Diagnostics::one(
            "pa.source_too_large",
            format!("source exceeds {MAX_SOURCE_BYTES} bytes"),
            0,
            source,
        ));
    }
    if let Some(offset) = source.find('\t') {
        return Err(Diagnostics::one(
            "pa.tab_indentation",
            "tabs are not allowed; use two spaces for indentation",
            offset,
            source,
        ));
    }

    let Some(document_pair) = PaParser::parse(Rule::document, source)
        .map_err(|error| pest_diagnostic(error, source))?
        .next()
    else {
        return Err(Diagnostics::one(
            "pa.syntax",
            "document is empty",
            0,
            source,
        ));
    };

    let mut state = ParserState::new(source);
    for line in document_pair.into_inner() {
        let Some(body) = line.into_inner().next() else {
            continue;
        };
        if state.declaration_limit_exceeded {
            continue;
        }
        state.handle_body(body);
    }
    state.finish()
}

struct ParserState<'a> {
    source: &'a str,
    result: Document,
    seen_version: bool,
    seen_kind: bool,
    seen_language: bool,
    seen_source_language: bool,
    section: Option<String>,
    current_context: String,
    current_message: Option<(String, Message, usize)>,
    current_message_numerus_seen: bool,
    declaration_count: usize,
    seen_contexts: HashSet<String>,
    declaration_limit_exceeded: bool,
    diagnostics: Vec<Diagnostic>,
    locations: DocumentLocations,
}

impl<'a> ParserState<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            result: Document {
                version: 0,
                kind: Kind::Variables,
                catalog: None,
                language: None,
                source_language: "en".to_owned(),
                messages: BTreeMap::new(),
                message_order: Vec::new(),
                comments: Vec::new(),
                values: Vec::new(),
            },
            seen_version: false,
            seen_kind: false,
            seen_language: false,
            seen_source_language: false,
            section: None,
            current_context: "Panta".to_owned(),
            current_message: None,
            current_message_numerus_seen: false,
            declaration_count: 0,
            seen_contexts: HashSet::new(),
            declaration_limit_exceeded: false,
            diagnostics: Vec::new(),
            locations: DocumentLocations::default(),
        }
    }

    fn finish(mut self) -> Result<Document, Diagnostics> {
        flush_message(
            &mut self.current_message,
            &mut self.result,
            &mut self.diagnostics,
            self.source,
        );
        validate_document(
            &self.result,
            self.seen_version,
            self.seen_kind,
            self.source,
            &self.locations,
            &mut self.diagnostics,
        );
        if self.diagnostics.is_empty() {
            Ok(self.result)
        } else {
            Err(Diagnostics {
                diagnostics: self.diagnostics,
            })
        }
    }

    fn handle_body(&mut self, body: Pair<'_, Rule>) {
        let body_offset = body.as_span().start();
        match body.as_rule() {
            Rule::blank => {}
            Rule::comment_line => self.handle_comment(body),
            Rule::version => self.handle_version(body, body_offset),
            Rule::kind => self.handle_kind(body, body_offset),
            Rule::catalog => {
                self.locations.catalog = Some(body_offset);
                set_header(
                    &mut self.result.catalog,
                    body,
                    "catalog",
                    self.source,
                    &mut self.diagnostics,
                    Rule::catalog_name,
                );
            }
            Rule::language => self.handle_language(body, body_offset),
            Rule::sourcelanguage => self.handle_source_language(body, body_offset),
            Rule::context => self.handle_context(body, body_offset),
            Rule::section => self.section = find_text(body, Rule::section_name),
            Rule::message => self.handle_message(body, body_offset),
            Rule::src
            | Rule::oldsrc
            | Rule::translation
            | Rule::status
            | Rule::comment_field
            | Rule::extra_field
            | Rule::numerus => self.handle_message_field(body, body_offset),
            Rule::entry => self.handle_entry(body, body_offset),
            _ => {}
        }
    }

    fn handle_comment(&mut self, body: Pair<'_, Rule>) {
        let comment = body.as_str().trim();
        if !comment.is_empty() {
            self.result.comments.push(comment.to_owned());
        }
    }

    fn handle_version(&mut self, body: Pair<'_, Rule>, offset: usize) {
        if self.seen_version {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.duplicate_header",
                "version is repeated",
                offset,
                self.source,
            );
            return;
        }
        self.seen_version = true;
        self.locations.version = Some(offset);
        self.result.version = find_text(body, Rule::integer)
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or_default();
    }

    fn handle_kind(&mut self, body: Pair<'_, Rule>, offset: usize) {
        if self.seen_kind {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.duplicate_header",
                "kind is repeated",
                offset,
                self.source,
            );
            return;
        }
        self.seen_kind = true;
        let Some(kind) = find_text(body, Rule::kind_name) else {
            return;
        };
        match kind.as_str() {
            "language" => self.result.kind = Kind::Language,
            "theme" => self.result.kind = Kind::Theme,
            "variables" => self.result.kind = Kind::Variables,
            _ => push_diagnostic(
                &mut self.diagnostics,
                "pa.unsupported_kind",
                format!("kind '{kind}' is not supported by this parser"),
                offset,
                self.source,
            ),
        }
    }

    fn handle_language(&mut self, body: Pair<'_, Rule>, offset: usize) {
        if self.seen_language {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.duplicate_header",
                "language is repeated",
                offset,
                self.source,
            );
            return;
        }
        self.seen_language = true;
        self.locations.language = Some(offset);
        self.result.language =
            find_text(body, Rule::locale_name).map(|value| normalize_locale(&value));
    }

    fn handle_source_language(&mut self, body: Pair<'_, Rule>, offset: usize) {
        if self.seen_source_language {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.duplicate_header",
                "sourcelanguage is repeated",
                offset,
                self.source,
            );
            return;
        }
        self.seen_source_language = true;
        self.locations.source_language = Some(offset);
        self.result.source_language = match find_text(body, Rule::locale_name) {
            Some(value) => normalize_locale(&value),
            None => "en".to_owned(),
        };
    }

    fn handle_context(&mut self, body: Pair<'_, Rule>, offset: usize) {
        flush_message(
            &mut self.current_message,
            &mut self.result,
            &mut self.diagnostics,
            self.source,
        );
        self.current_context = match find_text(body, Rule::context_name) {
            Some(value) => value.trim().to_owned(),
            None => "Panta".to_owned(),
        };
        if !self.seen_contexts.insert(self.current_context.clone()) {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.duplicate_context",
                format!("context '{}' is repeated", self.current_context),
                offset,
                self.source,
            );
        }
        self.section = None;
    }

    fn handle_message(&mut self, body: Pair<'_, Rule>, offset: usize) {
        flush_message(
            &mut self.current_message,
            &mut self.result,
            &mut self.diagnostics,
            self.source,
        );
        self.declaration_limit_exceeded = count_declaration(
            &mut self.declaration_count,
            &mut self.diagnostics,
            offset,
            self.source,
        );
        if self.declaration_limit_exceeded {
            return;
        }
        self.seen_contexts.insert(self.current_context.clone());
        let id = find_message_key(body, self.source, &mut self.diagnostics).unwrap_or_default();
        if id.is_empty() {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.empty_id",
                "language entry requires an id",
                offset,
                self.source,
            );
            return;
        }
        let key = message_key(&self.current_context, &id);
        self.locations.messages.insert(
            key.clone(),
            MessageLocations {
                declaration: offset,
                ..MessageLocations::default()
            },
        );
        self.current_message = Some((
            key,
            Message {
                context: self.current_context.clone(),
                id,
                source: String::new(),
                old_source: None,
                translations: BTreeMap::new(),
                status: None,
                comment: None,
                extra: None,
                numerus: false,
            },
            offset,
        ));
        self.current_message_numerus_seen = false;
    }

    fn handle_message_field(&mut self, body: Pair<'_, Rule>, offset: usize) {
        let rule = body.as_rule();
        let Some((key, message, _)) = self.current_message.as_mut() else {
            let label = match rule {
                Rule::src => "src",
                Rule::oldsrc => "oldsrc",
                Rule::translation => "tr",
                Rule::status => "st",
                Rule::comment_field => "comment",
                Rule::extra_field => "extra",
                Rule::numerus => "numerus",
                _ => "field",
            };
            push_diagnostic(
                &mut self.diagnostics,
                "pa.field_without_message",
                format!("{label} must follow a message id"),
                offset,
                self.source,
            );
            return;
        };

        match rule {
            Rule::src => {
                let value = field_value(body, self.source, &mut self.diagnostics);
                if message.source.is_empty() {
                    message.source = value;
                } else {
                    duplicate_field(&mut self.diagnostics, "src", offset, self.source);
                }
            }
            Rule::oldsrc => {
                let value = field_value(body, self.source, &mut self.diagnostics);
                if message.old_source.is_none() {
                    message.old_source = Some(value);
                } else {
                    duplicate_field(&mut self.diagnostics, "oldsrc", offset, self.source);
                }
            }
            Rule::translation => {
                self.locations
                    .messages
                    .entry(key.clone())
                    .or_default()
                    .translation = Some(offset);
                let forms = translation_value(body, self.source, &mut self.diagnostics);
                let locale = self
                    .result
                    .language
                    .clone()
                    .unwrap_or_else(|| self.result.source_language.clone());
                if message
                    .translations
                    .insert(locale, Translation { forms })
                    .is_some()
                {
                    duplicate_field(&mut self.diagnostics, "tr", offset, self.source);
                }
            }
            Rule::status => {
                if message.status.is_some() {
                    duplicate_field(&mut self.diagnostics, "st", offset, self.source);
                }
                if let Some(value) = find_text(body, Rule::status_name) {
                    message.status = match value.as_str() {
                        "finished" => Some(Status::Finished),
                        "unfinished" => Some(Status::Unfinished),
                        "vanished" => Some(Status::Vanished),
                        _ => None,
                    };
                }
            }
            Rule::comment_field => {
                if message.comment.is_some() {
                    duplicate_field(&mut self.diagnostics, "comment", offset, self.source);
                }
                message.comment = Some(field_value(body, self.source, &mut self.diagnostics));
            }
            Rule::extra_field => {
                if message.extra.is_some() {
                    duplicate_field(&mut self.diagnostics, "extra", offset, self.source);
                }
                message.extra = Some(field_value(body, self.source, &mut self.diagnostics));
            }
            Rule::numerus => {
                if self.current_message_numerus_seen {
                    duplicate_field(&mut self.diagnostics, "numerus", offset, self.source);
                } else if let Some(value) = find_text(body, Rule::boolean) {
                    self.current_message_numerus_seen = true;
                    message.numerus = value == "true";
                }
            }
            _ => {}
        }
    }

    fn handle_entry(&mut self, body: Pair<'_, Rule>, offset: usize) {
        self.declaration_limit_exceeded = count_declaration(
            &mut self.declaration_count,
            &mut self.diagnostics,
            offset,
            self.source,
        );
        if self.declaration_limit_exceeded {
            return;
        }
        let mut parts = body.into_inner();
        let Some(key) = parts.next().map(|pair| pair.as_str().to_owned()) else {
            return;
        };
        let Some(value_pair) = parts.next() else {
            return;
        };
        if self.section.as_deref() != Some("values") {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.entry_outside_section",
                "value entry must be inside values",
                offset,
                self.source,
            );
            return;
        }
        if key.contains('_') {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.invalid_key",
                format!("value key '{key}' must use kebab-case"),
                offset,
                self.source,
            );
            return;
        }
        let (value_type, expression, expression_start, expression_end) =
            typed_entry(value_pair, self.source, &mut self.diagnostics);
        if self.result.values.iter().any(|item| item.name == key) {
            push_diagnostic(
                &mut self.diagnostics,
                "pa.duplicate_key",
                format!("value key '{key}' is repeated"),
                offset,
                self.source,
            );
        } else if let Some(value_type) = value_type {
            self.result.values.push(Variable {
                name: key,
                value_type,
                expression,
                expression_start,
                expression_end,
            });
        }
    }
}

fn count_declaration(
    count: &mut usize,
    diagnostics: &mut Vec<Diagnostic>,
    offset: usize,
    source: &str,
) -> bool {
    *count += 1;
    if *count <= MAX_DECLARATIONS {
        return false;
    }

    push_diagnostic(
        diagnostics,
        "pa.too_many_declarations",
        format!("more than {MAX_DECLARATIONS} declarations"),
        offset,
        source,
    );
    true
}

fn duplicate_field(diagnostics: &mut Vec<Diagnostic>, field: &str, offset: usize, source: &str) {
    push_diagnostic(
        diagnostics,
        "pa.duplicate_field",
        format!("{field} is repeated"),
        offset,
        source,
    );
}

fn set_header(
    target: &mut Option<String>,
    body: Pair<'_, Rule>,
    name: &str,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
    value_rule: Rule,
) {
    if target.is_some() {
        push_diagnostic(
            diagnostics,
            "pa.duplicate_header",
            format!("{name} is repeated"),
            body.as_span().start(),
            source,
        );
        return;
    }
    *target = find_text(body, value_rule);
}

fn flush_message(
    current: &mut Option<(String, Message, usize)>,
    result: &mut Document,
    diagnostics: &mut Vec<Diagnostic>,
    source: &str,
) {
    let Some((key, message, message_offset)) = current.take() else {
        return;
    };
    if message.source.is_empty() {
        push_diagnostic(
            diagnostics,
            "pa.missing_src",
            format!("message '{}' requires src", message.id),
            message_offset,
            source,
        );
    }
    if result.messages.insert(key.clone(), message).is_some() {
        push_diagnostic(
            diagnostics,
            "pa.duplicate_message",
            "context and id are repeated",
            message_offset,
            source,
        );
    } else {
        result.message_order.push(key);
    }
}

fn find_text(body: Pair<'_, Rule>, rule: Rule) -> Option<String> {
    if body.as_rule() == rule {
        return Some(body.as_str().to_owned());
    }
    body.into_inner().find_map(|pair| find_text(pair, rule))
}

fn find_message_key(
    body: Pair<'_, Rule>,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<String> {
    find_pair(body.clone(), Rule::bare_key)
        .or_else(|| find_pair(body, Rule::quoted))
        .map(|pair| decode_pair_value(pair, source, diagnostics))
}

fn field_value(body: Pair<'_, Rule>, source: &str, diagnostics: &mut Vec<Diagnostic>) -> String {
    find_pair(body.clone(), Rule::quoted)
        .or_else(|| find_pair(body, Rule::scalar))
        .map(|pair| decode_pair_value(pair, source, diagnostics))
        .unwrap_or_default()
}

fn translation_value(
    body: Pair<'_, Rule>,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<String> {
    if let Some(array) = find_pair(body.clone(), Rule::array) {
        return array
            .into_inner()
            .filter(|pair| pair.as_rule() == Rule::quoted)
            .map(|pair| decode_pair_value(pair, source, diagnostics))
            .collect();
    }
    vec![field_value(body, source, diagnostics)]
}

fn find_pair(body: Pair<'_, Rule>, rule: Rule) -> Option<Pair<'_, Rule>> {
    if body.as_rule() == rule {
        Some(body)
    } else {
        body.into_inner().find_map(|pair| find_pair(pair, rule))
    }
}

fn message_key(context: &str, id: &str) -> String {
    format!("{context}\u{1f}{id}")
}

fn typed_entry(
    value_pair: Pair<'_, Rule>,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Option<ValueType>, String, usize, usize) {
    if value_pair.as_rule() != Rule::typed_value {
        push_diagnostic(
            diagnostics,
            "pa.value_type",
            "values require type = expression",
            0,
            source,
        );
        return (None, String::new(), 0, 0);
    }
    let value_type =
        find_text(value_pair.clone(), Rule::type_name).and_then(|value| parse_value_type(&value));
    let expression = find_pair(value_pair, Rule::scalar);
    let (expression, start, end) = expression.map_or_else(
        || (String::new(), 0, 0),
        |pair| {
            let span = pair.as_span();
            let expression = trim_unescaped_trailing_whitespace(pair.as_str());
            (
                expression.to_owned(),
                span.start(),
                span.start() + expression.len(),
            )
        },
    );
    (value_type, expression, start, end)
}

fn trim_unescaped_trailing_whitespace(value: &str) -> &str {
    let bytes = value.as_bytes();
    let mut end = bytes.len();
    while end > 0 && matches!(bytes[end - 1], b' ' | b'\t') {
        let mut slash_count = 0;
        let mut cursor = end - 1;
        while cursor > 0 && bytes[cursor - 1] == b'\\' {
            slash_count += 1;
            cursor -= 1;
        }
        if slash_count % 2 == 1 {
            break;
        }
        end -= 1;
    }
    &value[..end]
}

fn decode_pair_value(
    pair: Pair<'_, Rule>,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> String {
    let span = pair.as_span();
    let raw = pair.as_str();
    if pair.as_rule() == Rule::quoted {
        let value = raw.strip_circumfix('"', '"').unwrap_or(raw);
        decode_scalar(value, source, span.start() + 1, diagnostics)
    } else {
        decode_scalar(raw, source, span.start(), diagnostics)
    }
}

fn decode_scalar(
    raw: &str,
    source: &str,
    source_offset: usize,
    diagnostics: &mut Vec<Diagnostic>,
) -> String {
    let raw = raw.trim_end_matches([' ', '\t']);
    let mut result = String::with_capacity(raw.len());
    let mut escape_offset = None;
    for (relative_offset, character) in raw.char_indices() {
        if let Some(escape_start) = escape_offset {
            match character {
                'n' => result.push('\n'),
                'r' => result.push('\r'),
                't' => result.push('\t'),
                ':' | '=' | ' ' | '\\' => result.push(character),
                _ => {
                    push_diagnostic(
                        diagnostics,
                        "pa.invalid_escape",
                        format!("unsupported escape \\{character}"),
                        source_offset + escape_start,
                        source,
                    );
                    result.push(character);
                }
            }
            escape_offset = None;
        } else if character == '\\' {
            escape_offset = Some(relative_offset);
        } else {
            result.push(character);
        }
    }
    if let Some(escape_start) = escape_offset {
        push_diagnostic(
            diagnostics,
            "pa.invalid_escape",
            "trailing escape",
            source_offset + escape_start,
            source,
        );
    }
    result
}

fn parse_value_type(value: &str) -> Option<ValueType> {
    match value {
        "bool" => Some(ValueType::Bool),
        "int" => Some(ValueType::Int),
        "real" => Some(ValueType::Real),
        "string" => Some(ValueType::String),
        "resource" => Some(ValueType::Resource),
        _ => None,
    }
}
