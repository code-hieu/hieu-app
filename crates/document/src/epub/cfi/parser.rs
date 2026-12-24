use std::fmt;

use super::{CfiPath, CfiRange, EpubCfi, IdAssertion, LocalPath, Offset, Step, TextAssertion};

/// A CFI syntax or unsupported-feature error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfiParseError {
    Invalid {
        position: usize,
        reason: &'static str,
    },
    Unsupported {
        position: usize,
        feature: &'static str,
    },
}

impl fmt::Display for CfiParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { position, reason } => {
                write!(formatter, "invalid CFI at byte {position}: {reason}")
            }
            Self::Unsupported { position, feature } => {
                write!(formatter, "unsupported CFI at byte {position}: {feature}")
            }
        }
    }
}

impl std::error::Error for CfiParseError {}

struct ParsedBracket {
    values: Vec<String>,
    parameters: Vec<ParsedParameter>,
}

struct ParsedParameter {
    text: String,
    position: usize,
    value_position: Option<usize>,
}

struct ParsedPath {
    path: CfiPath,
    side_bias: bool,
}

struct ParsedLocalPath {
    path: LocalPath,
    side_bias: bool,
}

impl EpubCfi {
    /// Parses a canonical `epubcfi(...)` point or simple range.
    pub fn parse(input: &str) -> Result<Self, CfiParseError> {
        let mut parser = Parser::new(input);
        parser.parse()
    }
}

struct Parser<'a> {
    input: &'a str,
    position: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, position: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.input[self.position..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += character.len_utf8();
        Some(character)
    }

    fn invalid<T>(&self, reason: &'static str) -> Result<T, CfiParseError> {
        Err(CfiParseError::Invalid {
            position: self.position,
            reason,
        })
    }

    fn unsupported<T>(&self, feature: &'static str) -> Result<T, CfiParseError> {
        Err(CfiParseError::Unsupported {
            position: self.position,
            feature,
        })
    }

    fn expect_literal(&mut self, literal: &str) -> Result<(), CfiParseError> {
        if self.rest().starts_with(literal) {
            self.position += literal.len();
            Ok(())
        } else {
            self.invalid("expected epubcfi(")
        }
    }

    fn expect(&mut self, expected: char, reason: &'static str) -> Result<(), CfiParseError> {
        if self.peek() == Some(expected) {
            self.bump();
            Ok(())
        } else {
            self.invalid(reason)
        }
    }

    fn parse_u32(&mut self, what: &'static str) -> Result<u32, CfiParseError> {
        let start = self.position;
        let mut value = 0u32;
        let mut digits = 0usize;
        while let Some(character) = self.peek()
            && character.is_ascii_digit()
        {
            self.bump();
            digits += 1;
            value = value
                .checked_mul(10)
                .and_then(|value| value.checked_add(character as u32 - '0' as u32))
                .ok_or(CfiParseError::Invalid {
                    position: start,
                    reason: "integer out of range",
                })?;
        }
        if digits == 0 {
            return self.invalid(what);
        }
        if digits > 1 && self.input.as_bytes()[start] == b'0' {
            return Err(CfiParseError::Invalid {
                position: start,
                reason: "leading zero in integer",
            });
        }
        Ok(value)
    }

    fn parse(&mut self) -> Result<EpubCfi, CfiParseError> {
        self.expect_literal("epubcfi(")?;
        let path = self.parse_absolute_path()?;
        if self.peek() == Some(')') {
            self.bump();
            if !self.rest().is_empty() {
                return self.invalid("trailing characters after CFI");
            }
            return Ok(EpubCfi::Point(path.path));
        }
        if self.peek() != Some(',') {
            return self.invalid("expected ')' or range separator");
        }
        if path.path.offset.is_some() {
            return self.invalid("range parent path cannot have an offset");
        }
        if path.side_bias {
            return self.unsupported("side bias in range");
        }
        self.bump();
        let start = self.parse_local_path(&path.path)?;
        self.expect(',', "expected second range separator")?;
        let end = self.parse_local_path(&path.path)?;
        if start.side_bias || end.side_bias {
            return self.unsupported("side bias in range");
        }
        self.expect(')', "expected closing parenthesis")?;
        if !self.rest().is_empty() {
            return self.invalid("trailing characters after CFI");
        }
        if end.path.steps.is_empty() && end.path.offset.is_none() {
            return self.invalid("empty range end");
        }
        Ok(EpubCfi::Range(CfiRange {
            parent: path.path,
            start: start.path,
            end: end.path,
        }))
    }

    fn parse_absolute_path(&mut self) -> Result<ParsedPath, CfiParseError> {
        let mut package_steps = Vec::new();
        let mut content_steps = Vec::new();
        let mut offset = None;
        let mut in_content = false;
        let mut side_bias = false;
        let mut last_step_odd = false;

        loop {
            match self.peek() {
                Some('/') => {
                    if offset.is_some() {
                        return self.invalid("step after character offset");
                    }
                    if last_step_odd {
                        return self.invalid("step after character-data step");
                    }
                    let (step, has_side_bias) = self.parse_step()?;
                    side_bias |= has_side_bias;
                    last_step_odd = step.index % 2 == 1;
                    if in_content {
                        content_steps.push(step);
                    } else {
                        package_steps.push(step);
                    }
                }
                Some('!') => {
                    if in_content {
                        return self.unsupported("nested CFI indirection");
                    }
                    if offset.is_some() {
                        return self.invalid("indirection after character offset");
                    }
                    if package_steps.is_empty() {
                        return self.invalid("indirection before package path");
                    }
                    self.bump();
                    in_content = true;
                    last_step_odd = false;
                }
                Some(':') => {
                    if offset.is_some() {
                        return self.invalid("duplicate character offset");
                    }
                    let last_step = if in_content {
                        content_steps.last().or_else(|| package_steps.last())
                    } else {
                        package_steps.last()
                    };
                    let (parsed, has_side_bias) = self.parse_character_offset(last_step)?;
                    offset = Some(parsed);
                    side_bias |= has_side_bias;
                }
                Some('~') => return self.unsupported("temporal CFI offset"),
                Some('@') => return self.unsupported("spatial CFI offset"),
                Some(',') | Some(')') => break,
                Some(_) => return self.invalid("unexpected character in CFI path"),
                None => return self.invalid("unexpected end of CFI"),
            }
        }

        if package_steps.is_empty() {
            return self.invalid("empty CFI path");
        }
        if in_content && content_steps.is_empty() && offset.is_none() {
            return self.invalid("trailing CFI indirection");
        }
        if offset.is_some() && content_steps.is_empty() && !in_content {
            return self.invalid("character offset without content path");
        }

        Ok(ParsedPath {
            path: CfiPath {
                package_steps,
                content_steps,
                offset,
            },
            side_bias,
        })
    }

    fn parse_local_path(&mut self, parent: &CfiPath) -> Result<ParsedLocalPath, CfiParseError> {
        let mut steps = Vec::new();
        let mut offset = None;
        let mut side_bias = false;
        let mut last_step_odd = parent
            .content_steps
            .last()
            .or_else(|| parent.package_steps.last())
            .is_some_and(|step| step.index % 2 == 1);

        loop {
            match self.peek() {
                Some('/') => {
                    if offset.is_some() {
                        return self.invalid("step after character offset");
                    }
                    if last_step_odd {
                        return self.invalid("step after character-data step");
                    }
                    let (step, has_side_bias) = self.parse_step()?;
                    side_bias |= has_side_bias;
                    last_step_odd = step.index % 2 == 1;
                    steps.push(step);
                }
                Some('!') => return self.unsupported("indirection inside range endpoint"),
                Some(':') => {
                    if offset.is_some() {
                        return self.invalid("duplicate character offset");
                    }
                    let last_step = steps
                        .last()
                        .or_else(|| parent.content_steps.last())
                        .or_else(|| parent.package_steps.last());
                    let (parsed, has_side_bias) = self.parse_character_offset(last_step)?;
                    offset = Some(parsed);
                    side_bias |= has_side_bias;
                }
                Some('~') => return self.unsupported("temporal CFI offset"),
                Some('@') => return self.unsupported("spatial CFI offset"),
                Some(',') | Some(')') => break,
                Some(_) => return self.invalid("unexpected character in CFI range path"),
                None => return self.invalid("unexpected end of CFI"),
            }
        }

        Ok(ParsedLocalPath {
            path: LocalPath { steps, offset },
            side_bias,
        })
    }

    fn parse_step(&mut self) -> Result<(Step, bool), CfiParseError> {
        self.expect('/', "expected step slash")?;
        let position = self.position;
        let index = self.parse_u32("expected step integer")?;
        if index == 0 {
            return Err(CfiParseError::Invalid {
                position,
                reason: "CFI step index must be positive",
            });
        }
        let (id_assertion, side_bias) = if self.peek() == Some('[') {
            let assertion_position = self.position;
            let bracket = self.parse_bracket()?;
            if let Some(position) = detect_side_bias(&bracket.parameters)? {
                return Err(CfiParseError::Invalid {
                    position,
                    reason: "side bias requires a character offset",
                });
            }
            let id = match bracket.values.as_slice() {
                [value] if !value.is_empty() => Some(IdAssertion { id: value.clone() }),
                [value] if value.is_empty() && !bracket.parameters.is_empty() => None,
                [value] if value.is_empty() => return self.invalid("empty step assertion"),
                _ => return self.invalid("invalid step assertion"),
            };
            if id.is_some() && index % 2 == 1 {
                return Err(CfiParseError::Invalid {
                    position: assertion_position,
                    reason: "ID assertion on character-data step",
                });
            }
            (id, false)
        } else {
            (None, false)
        };
        Ok((
            Step {
                index,
                id_assertion,
            },
            side_bias,
        ))
    }

    fn parse_character_offset(
        &mut self,
        last_step: Option<&Step>,
    ) -> Result<(Offset, bool), CfiParseError> {
        let offset_position = self.position;
        self.expect(':', "expected character offset")?;
        let Some(last_step) = last_step else {
            return Err(CfiParseError::Unsupported {
                position: offset_position,
                feature: "character offset without text node",
            });
        };
        if last_step.index % 2 == 0 {
            return Err(CfiParseError::Unsupported {
                position: offset_position,
                feature: "character offset on element step",
            });
        }
        let utf16_offset = self.parse_u32("expected character offset integer")?;
        let (text_assertion, side_bias) = if self.peek() == Some('[') {
            let bracket = self.parse_bracket()?;
            let side_bias = detect_side_bias(&bracket.parameters)?.is_some();
            let assertion = match bracket.values.as_slice() {
                [value] if value.is_empty() && !bracket.parameters.is_empty() => None,
                [value] if value.is_empty() => return self.invalid("empty text assertion"),
                [value] => Some(TextAssertion {
                    before: Some(value.clone()),
                    after: None,
                }),
                [before, after] => {
                    if before.is_empty() && after.is_empty() && bracket.parameters.is_empty() {
                        return self.invalid("empty text assertion");
                    }
                    if before.is_empty() && after.is_empty() {
                        None
                    } else {
                        Some(TextAssertion {
                            before: (!before.is_empty()).then(|| before.clone()),
                            after: (!after.is_empty()).then(|| after.clone()),
                        })
                    }
                }
                _ => return self.invalid("too many text assertion fields"),
            };
            (assertion, side_bias)
        } else {
            (None, false)
        };
        Ok((
            Offset::Character {
                utf16_offset,
                text_assertion,
            },
            side_bias,
        ))
    }

    fn parse_bracket(&mut self) -> Result<ParsedBracket, CfiParseError> {
        self.expect('[', "expected assertion bracket")?;
        let mut values = vec![String::new()];
        let mut parameters = Vec::new();
        let mut in_parameters = false;
        let mut parameter = String::new();
        let mut parameter_position = None;
        let mut value_position = None;
        let mut saw_equals = false;

        loop {
            let position = self.position;
            let Some(character) = self.bump() else {
                return self.invalid("unclosed CFI assertion");
            };
            match character {
                '^' => {
                    let Some(escaped) = self.bump() else {
                        return self.invalid("unterminated CFI escape");
                    };
                    if !matches!(escaped, '^' | '[' | ']' | '(' | ')' | ',' | ';' | '=') {
                        return Err(CfiParseError::Invalid {
                            position,
                            reason: "invalid CFI escape",
                        });
                    }
                    if in_parameters {
                        parameter_position.get_or_insert(position);
                        if saw_equals && value_position.is_none() {
                            value_position = Some(position);
                        }
                        parameter.push(escaped);
                    } else {
                        values
                            .last_mut()
                            .expect("assertion values are never empty")
                            .push(escaped);
                    }
                }
                ']' => {
                    if in_parameters {
                        if parameter.is_empty() {
                            return Err(CfiParseError::Invalid {
                                position,
                                reason: "empty assertion parameter",
                            });
                        }
                        parameters.push(ParsedParameter {
                            text: std::mem::take(&mut parameter),
                            position: parameter_position
                                .take()
                                .expect("nonempty parameter has a position"),
                            value_position,
                        });
                    }
                    break;
                }
                '[' => return self.invalid("unescaped '[' in assertion"),
                '(' | ')' => return self.invalid("unescaped parenthesis in assertion"),
                ';' => {
                    if in_parameters {
                        if parameter.is_empty() {
                            return self.invalid("empty assertion parameter");
                        }
                        parameters.push(ParsedParameter {
                            text: std::mem::take(&mut parameter),
                            position: parameter_position
                                .take()
                                .expect("nonempty parameter has a position"),
                            value_position,
                        });
                        parameter_position = None;
                        value_position = None;
                        saw_equals = false;
                    } else {
                        in_parameters = true;
                    }
                }
                ',' => {
                    if in_parameters {
                        parameter_position.get_or_insert(position);
                        if saw_equals && value_position.is_none() {
                            value_position = Some(position);
                        }
                        parameter.push(',');
                    } else {
                        values.push(String::new());
                    }
                }
                '=' => {
                    if !in_parameters {
                        return self.invalid("unescaped '=' in assertion value");
                    }
                    parameter_position.get_or_insert(position);
                    if saw_equals {
                        if value_position.is_none() {
                            value_position = Some(position);
                        }
                    } else {
                        saw_equals = true;
                    }
                    parameter.push('=');
                }
                _ => {
                    if in_parameters {
                        parameter_position.get_or_insert(position);
                        if saw_equals && value_position.is_none() {
                            value_position = Some(position);
                        }
                        parameter.push(character);
                    } else {
                        values
                            .last_mut()
                            .expect("assertion values are never empty")
                            .push(character);
                    }
                }
            }
        }
        Ok(ParsedBracket { values, parameters })
    }
}

fn detect_side_bias(parameters: &[ParsedParameter]) -> Result<Option<usize>, CfiParseError> {
    let mut side_bias = None;
    for parameter in parameters {
        let Some((name, value)) = parameter.text.split_once('=') else {
            return Err(CfiParseError::Invalid {
                position: parameter.position,
                reason: "assertion parameter without '='",
            });
        };
        if name.is_empty() {
            return Err(CfiParseError::Invalid {
                position: parameter.position,
                reason: "empty assertion parameter name",
            });
        }
        if name == "s" {
            if value != "a" && value != "b" {
                return Err(CfiParseError::Invalid {
                    position: parameter.value_position.unwrap_or(parameter.position),
                    reason: "invalid side bias",
                });
            }
            side_bias.get_or_insert(parameter.position);
        }
    }
    Ok(side_bias)
}
