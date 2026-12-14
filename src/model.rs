//! Phase 1 (design D-3): the strict typed model of one pipeline file.
//!
//! serde's `deny_unknown_fields` enforces unknown-key rejection at every level
//! (its message names the offending key and lists the valid ones); every
//! *shape* rule the spec adds on top — the `in:` entry union, scalar-only `out:`
//! entries, the `params` bare-name sequence, `publish` listhood, the
//! all-or-nothing `retry`, the reserved `runtime`, the single-key `trigger` —
//! is enforced by a custom deserializer below, replacing serde's contentless
//! union errors with teaching messages (an `untagged` enum was rejected for
//! exactly that: serde-rs/serde#2157 / #3083).
//!
//! Custom errors are tagged `[@rule-id] message`; `violation_from_error`
//! recovers the rule from the tag (or classifies serde's own message) and
//! keeps serde_norway's line/column location.

use serde::Deserialize;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

use crate::report::Violation;

/// Parse one pipeline file (phase 1). serde_norway aborts a file at its first
/// error, so `Err` carries that single violation; the completeness contract is
/// per run across files (spec), not per file.
pub fn parse_pipeline(file: &str, text: &str) -> Result<PipelineFile, Vec<Violation>> {
    serde_norway::from_str::<PipelineFile>(text)
        .map_err(|err| vec![violation_from_error(file, &err)])
}

/// Turn a serde_norway error into a `Violation`: rule from a `[@rule]` tag if
/// present, else classified from serde's message; location from the error's
/// `Location` (serde_norway fills the mark for custom errors on its way out).
fn violation_from_error(file: &str, err: &serde_norway::Error) -> Violation {
    let loc = err.location();
    let mut body = err.to_string();
    if let Some(loc) = &loc {
        // Display appends the location ("at line L column C" — no comma in
        // serde_norway; serde_yaml's comma variant is matched too); the
        // renderer prints the location itself.
        for suffix in [
            format!(" at line {}, column {}", loc.line(), loc.column()),
            format!(" at line {} column {}", loc.line(), loc.column()),
        ] {
            if let Some(stripped) = body.strip_suffix(suffix.as_str()) {
                body = stripped.to_owned();
                break;
            }
        }
    }
    let (rule, message) = extract_rule(body);
    let mut violation = Violation::new(file, &rule, message);
    if let Some(loc) = loc {
        violation = violation.at(loc.line(), loc.column());
    }
    violation
}

/// Pull the `[@rule]` tag out of the message; without one, classify serde's
/// standard phrasings. The path prefix serde_norway prepends (`nodes[0]: `)
/// is kept in the message — it *is* the key-path the spec asks for.
///
/// A tag only counts at message start or right after serde's path prefix
/// (which ends `": "`). File content is quoted by serde in backticks
/// (field names) or double quotes (values), and a path prefix contains
/// neither — so a crafted key like ``a: [@evil] b`` cannot forge a rule id.
fn extract_rule(body: String) -> (String, String) {
    if let Some(start) = body.find("[@")
        && let Some(rel) = body[start..].find("] ")
        && (start == 0
            || (body[..start].ends_with(": ")
                && !body[..start].contains('`')
                && !body[..start].contains('"')))
    {
        let rule = body[start + 2..start + rel].to_owned();
        let mut message = String::new();
        message.push_str(&body[..start]);
        message.push_str(&body[start + rel + 2..]);
        return (rule, message);
    }
    let rule = if body.contains("unknown field") {
        "unknown-field"
    } else if body.contains("missing field") {
        "missing-field"
    } else if body.contains("invalid type") || body.contains("invalid value") {
        "invalid-type"
    } else if body.contains("duplicate key")
        || body.contains("duplicate field")
        || body.contains("duplicate entry")
    {
        // serde words duplicates by context: "duplicate field `name`" in
        // structs, "duplicate entry with key …" in content maps. The YAML
        // itself is valid — this must not read as a syntax error.
        "duplicate-key"
    } else if body.contains("more than one document") {
        // Valid YAML, wrong file shape: one pipeline per file.
        "multi-document"
    } else {
        "yaml-syntax"
    };
    (rule.to_owned(), body)
}

/// Raise a teaching error tagged with its rule id.
fn reject<T, E: de::Error>(rule: &str, message: impl fmt::Display) -> Result<T, E> {
    Err(E::custom(format!("[@{rule}] {message}")))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineFile {
    /// Pipeline-level params: a sequence of bare names, no types, no defaults.
    #[serde(default, deserialize_with = "deserialize_params")]
    pub params: Vec<String>,
    /// Absent or `{}` means the pipeline publishes no triggers.
    #[serde(default)]
    pub trigger: Option<Trigger>,
    /// Required and non-empty; node `name` is required per node.
    #[serde(deserialize_with = "deserialize_nodes")]
    pub nodes: Vec<Node>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub name: String,
    #[serde(rename = "in", default, deserialize_with = "null_to_empty")]
    pub inputs: Vec<InputEntry>,
    #[serde(default, deserialize_with = "deserialize_outputs")]
    pub out: Vec<String>,
    /// Shape-checked, values never interpreted (spec: v1 does not read them).
    #[serde(default)]
    #[allow(dead_code)] // read by the runner, which arrives in a later change
    pub retry: Option<Retry>,
    #[serde(default, deserialize_with = "null_to_empty")]
    pub secrets: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    // read by the executor's change; v1 accepts only `process` (spec: process-only, others rejected)
    pub runtime: Option<Runtime>,
}

/// `retry: {count: …, backoff: …}` — both keys or no `retry` at all; the
/// values are free-form and checked by nobody in v1.
#[derive(Debug)]
pub struct Retry {
    #[allow(dead_code)]
    pub count: serde_norway::Value,
    #[allow(dead_code)]
    pub backoff: serde_norway::Value,
}

/// `trigger:` has exactly one key: `publish:` — a sequence of fully qualified
/// `pipeline/node.output` entries. Cron lives in the real crontab (D14).
#[derive(Debug)]
pub struct Trigger {
    pub publish: Option<Vec<String>>,
}

/// One `in:` entry — the scalar-or-mapping union, hand-written (design D-3).
#[derive(Debug)]
pub enum InputEntry {
    /// Bare scalar: a same-pipeline `node.output` reference.
    Scalar { reference: String },
    /// Mapping form: `from:` plus optional `as:` rename.
    Mapping {
        from: String,
        as_name: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runtime {
    Process,
}

// ---------------------------------------------------------------------------
// custom deserializers
// ---------------------------------------------------------------------------

/// `in:` and `secrets:` accept YAML null as empty, matching `out:`, `params:`,
/// `retry:`, and `runtime:` (an omitted list and an empty one mean the same).
fn null_to_empty<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    Vec<T>: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_params<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct ParamsVisitor;

    impl<'de> Visitor<'de> for ParamsVisitor {
        type Value = Vec<String>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a list of bare param names, e.g. `params: [month]`")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut params = Vec::new();
            while let Some(name) = seq.next_element::<ParamName>()? {
                params.push(name.0);
            }
            Ok(params)
        }

        fn visit_map<A: MapAccess<'de>>(self, _map: A) -> Result<Self::Value, A::Error> {
            reject(
                "params-shape",
                "`params` is a sequence of bare names (`params: [month]`) — params have no \
                 types and no defaults in the file; callers pass values at run time \
                 (`octo run <pipeline> --param name=value`)",
            )
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
    }

    deserializer.deserialize_any(ParamsVisitor)
}

/// One element of `params:` — must be a bare string name.
struct ParamName(String);

impl<'de> Deserialize<'de> for ParamName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ParamNameVisitor;

        impl<'de> Visitor<'de> for ParamNameVisitor {
            type Value = ParamName;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a bare param name")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(ParamName(v.to_owned()))
            }

            fn visit_map<A: MapAccess<'de>>(self, _map: A) -> Result<Self::Value, A::Error> {
                reject(
                    "params-shape",
                    "each `params` entry is a bare name (`params: [month]`) — no mappings, no \
                     defaults; give values at run time: `--param name=value`",
                )
            }
        }

        deserializer.deserialize_any(ParamNameVisitor)
    }
}

fn deserialize_nodes<'de, D>(deserializer: D) -> Result<Vec<Node>, D::Error>
where
    D: Deserializer<'de>,
{
    struct NodesVisitor;

    impl<'de> Visitor<'de> for NodesVisitor {
        type Value = Vec<Node>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a non-empty list of nodes")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut nodes = Vec::new();
            while let Some(node) = seq.next_element::<Node>()? {
                nodes.push(node);
            }
            if nodes.is_empty() {
                return reject("empty-nodes", "a pipeline must declare at least one node");
            }
            Ok(nodes)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            reject("empty-nodes", "a pipeline must declare at least one node")
        }
    }

    deserializer.deserialize_any(NodesVisitor)
}

fn deserialize_outputs<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OutputsVisitor;

    impl<'de> Visitor<'de> for OutputsVisitor {
        type Value = Vec<String>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a list of plain output names, e.g. `out: [vm_list]`")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut outputs = Vec::new();
            while let Some(name) = seq.next_element::<OutEntry>()? {
                outputs.push(name.0);
            }
            Ok(outputs)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
    }

    deserializer.deserialize_any(OutputsVisitor)
}

/// One `out:` entry — a plain name, never a mapping (attributes were dropped
/// from the v1 blob: D27).
struct OutEntry(String);

impl<'de> Deserialize<'de> for OutEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OutEntryVisitor;

        impl<'de> Visitor<'de> for OutEntryVisitor {
            type Value = OutEntry;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a plain output name")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(OutEntry(v.to_owned()))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut keys = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    keys.push(format!("`{key}`"));
                    // skip the value without assuming its type
                    map.next_value::<serde_norway::Value>()?;
                }
                reject(
                    "out-entry-shape",
                    format!(
                        "output entries are plain names in v1 (e.g. `- vm_list`), not mappings \
                         (found key(s) {}); output attributes are deferred to the format system \
                         (D27)",
                        if keys.is_empty() {
                            "none".to_owned()
                        } else {
                            keys.join(", ")
                        }
                    ),
                )
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                reject(
                    "out-entry-shape",
                    "output entries are plain names (`out: [vm_list]`) — an empty entry is not one",
                )
            }
        }

        deserializer.deserialize_any(OutEntryVisitor)
    }
}

impl<'de> Deserialize<'de> for Retry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RetryVisitor;

        impl<'de> Visitor<'de> for RetryVisitor {
            type Value = Retry;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a mapping with `count` and `backoff`, e.g. `{count: 3, backoff: 5m}`")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut count = None;
                let mut backoff = None;
                while let Some(key) = map.next_key::<String>()? {
                    let value = map.next_value::<serde_norway::Value>()?;
                    match key.as_str() {
                        "count" if count.is_none() => count = Some(value),
                        "backoff" if backoff.is_none() => backoff = Some(value),
                        // A repeat of a real key must say "given twice",
                        // never call a present key a non-key.
                        "count" | "backoff" => {
                            return reject(
                                "duplicate-key",
                                format!(
                                    "`{key}` is given twice — `retry:` takes `count` and \
                                     `backoff` each exactly once",
                                ),
                            );
                        }
                        other => {
                            return reject(
                                "retry-shape",
                                format!(
                                    "`{other}` is not a `retry` key — `retry:` takes exactly \
                                     `count` and `backoff`, or is omitted (default: 2 retries)"
                                ),
                            );
                        }
                    }
                }
                match (count, backoff) {
                    (Some(count), Some(backoff)) => Ok(Retry { count, backoff }),
                    (missing_count, missing_backoff) => {
                        let mut missing = Vec::new();
                        if missing_count.is_none() {
                            missing.push("`count`");
                        }
                        if missing_backoff.is_none() {
                            missing.push("`backoff`");
                        }
                        reject(
                            "retry-shape",
                            format!(
                                "`retry:` takes both {} or neither — add the missing \
                                 key(s) or omit `retry:`",
                                missing.join(" and ")
                            ),
                        )
                    }
                }
            }
        }

        deserializer.deserialize_any(RetryVisitor)
    }
}

impl<'de> Deserialize<'de> for Trigger {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TriggerVisitor;

        impl<'de> Visitor<'de> for TriggerVisitor {
            type Value = Trigger;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a `trigger:` mapping whose only key is `publish:`, or nothing")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut publish = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "publish" if publish.is_none() => {
                            publish = Some(map.next_value::<PublishList>()?.0);
                        }
                        "publish" => {
                            return reject(
                                "duplicate-key",
                                "`publish:` is given twice — merge the entries into one \
                                 `publish:` list",
                            );
                        }
                        "cron" => {
                            return reject(
                                "unknown-field",
                                "`cron:` is not a trigger key — schedules live in the real \
                                 crontab, which calls `octo run` (D14); `trigger:` has exactly \
                                 one key: `publish:`",
                            );
                        }
                        other => {
                            return reject(
                                "unknown-field",
                                format!(
                                    "unknown trigger key `{other}` — `trigger:` has exactly one \
                                     key: `publish:`"
                                ),
                            );
                        }
                    }
                }
                Ok(Trigger { publish })
            }
        }

        deserializer.deserialize_any(TriggerVisitor)
    }
}

/// `publish:` must be a list — a bare entry gets a message teaching the list form.
struct PublishList(Vec<String>);

impl<'de> Deserialize<'de> for PublishList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PublishVisitor;

        impl<'de> Visitor<'de> for PublishVisitor {
            type Value = PublishList;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list of `pipeline/node.output` trigger entries")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = seq.next_element::<String>()? {
                    entries.push(entry);
                }
                Ok(PublishList(entries))
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                reject(
                    "publish-shape",
                    format!(
                        "`publish:` is a LIST of trigger entries, not a bare one — write \
                         `publish: [{v}]`"
                    ),
                )
            }

            fn visit_map<A: MapAccess<'de>>(self, _map: A) -> Result<Self::Value, A::Error> {
                reject(
                    "publish-shape",
                    "`publish:` is a LIST of `pipeline/node.output` entries — write \
                     `publish: [pipeline/node.output]`",
                )
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                reject(
                    "publish-shape",
                    "`publish:` is a LIST of trigger entries — give it entries \
                     (`publish: [pipeline/node.output]`) or omit `publish:`",
                )
            }
        }

        deserializer.deserialize_any(PublishVisitor)
    }
}

impl<'de> Deserialize<'de> for InputEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InputVisitor;

        impl<'de> Visitor<'de> for InputVisitor {
            type Value = InputEntry;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a `node.output` string or a `from:`/`as:` mapping")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                if v.contains('/') {
                    return reject(
                        "cross-pipeline-scalar-input",
                        format!(
                            "a bare scalar input is a same-pipeline `node.output` reference; \
                             cross-pipeline inputs use the mapping form: `from: {v}`"
                        ),
                    );
                }
                Ok(InputEntry::Scalar {
                    reference: v.to_owned(),
                })
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut from = None;
                let mut as_name = None;
                while let Some(key) = map.next_key::<String>()? {
                    let set = |slot: &mut Option<String>, value: String| {
                        if slot.is_some() {
                            return reject(
                                "input-entry-shape",
                                format!("`{key}` is given twice in one `in:` entry"),
                            );
                        }
                        *slot = Some(value);
                        Ok(())
                    };
                    match key.as_str() {
                        "from" => set(&mut from, map.next_value::<String>()?)?,
                        "as" => set(&mut as_name, map.next_value::<String>()?)?,
                        other => {
                            return reject(
                                "input-entry-shape",
                                format!(
                                    "unknown `in:` entry key `{other}` — an entry is a \
                                     `node.output` string or a mapping with `from:` (required) \
                                     and `as:` (optional)"
                                ),
                            );
                        }
                    }
                }
                match from {
                    Some(from) => Ok(InputEntry::Mapping { from, as_name }),
                    None => reject(
                        "input-entry-shape",
                        "`from:` is required in an `in:` entry mapping (e.g. `from: vms.vm_list`) \
                         — optional `as:` renames the input's edge",
                    ),
                }
            }

            fn visit_seq<A: SeqAccess<'de>>(self, _seq: A) -> Result<Self::Value, A::Error> {
                reject(
                    "input-entry-shape",
                    "`in:` entries are not nested lists — an entry is a `node.output` string \
                     (e.g. `vms.vm_list`) or a `from:`/`as:` mapping",
                )
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                reject(
                    "input-entry-shape",
                    "expected a `node.output` string or a `from:`/`as:` mapping, found an empty \
                     entry",
                )
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                reject(
                    "input-entry-shape",
                    format!(
                        "expected a `node.output` string or a `from:`/`as:` mapping, found the \
                         number `{v}`"
                    ),
                )
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                self.visit_i64(v as i64)
            }

            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                reject(
                    "input-entry-shape",
                    format!(
                        "expected a `node.output` string or a `from:`/`as:` mapping, found the \
                         boolean `{v}`"
                    ),
                )
            }
        }

        deserializer.deserialize_any(InputVisitor)
    }
}

impl<'de> Deserialize<'de> for Runtime {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RuntimeVisitor;

        impl<'de> Visitor<'de> for RuntimeVisitor {
            type Value = Runtime;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("the runtime name `process`")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                match v {
                    "process" => Ok(Runtime::Process),
                    other => reject(
                        "runtime-unsupported",
                        format!(
                            "runtime `{other}` is not implemented in v1 — `runtime:` accepts \
                             only `process` (omitting it means the same); the key is reserved \
                             so a future container executor arrives without a schema change \
                             (D18)",
                        ),
                    ),
                }
            }
        }

        deserializer.deserialize_any(RuntimeVisitor)
    }
}

// ---------------------------------------------------------------------------
// tests: phase-1 schema and shape rules (tasks 2.1, 2.2)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> PipelineFile {
        parse_pipeline("test.yaml", text).unwrap_or_else(|errors| {
            panic!("expected acceptance, got: {}", report_preview(&errors))
        })
    }

    fn reject_case(text: &str) -> Violation {
        match parse_pipeline("test.yaml", text) {
            Ok(_) => panic!("expected rejection, file was accepted: {text}"),
            Err(errors) => {
                assert_eq!(errors.len(), 1, "expected exactly one violation");
                errors.into_iter().next().unwrap()
            }
        }
    }

    fn report_preview(errors: &[Violation]) -> String {
        errors
            .iter()
            .map(|v| format!("[{}] {}", v.rule, v.message))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Rejects with the rule id and confirms the message names the given terms.
    #[track_caller]
    fn assert_rejects(text: &str, rule: &str, names: &[&str]) -> Violation {
        let violation = reject_case(text);
        assert_eq!(violation.rule, rule, "unexpected rule for: {text}");
        for term in names {
            assert!(
                violation.message.contains(term),
                "message for {text:?} must name {term:?}, got: {}",
                violation.message
            );
        }
        violation
    }

    // -- accepted shapes -----------------------------------------------------

    #[test]
    fn anchor_workload_file_is_accepted() {
        // The IDEA.md anchor-workload shape, pipeline stem `openstack_usage`.
        let model = parse(
            r#"
params: [month]

trigger:
  publish: [inventory/ports.port_list]

nodes:
  - name: vms
    out: [vm_list]
  - name: ports
    in: [vms.vm_list]
    out: [port_list]
    retry: {count: 3, backoff: 5m}
    secrets: [OS_TOKEN]
  - name: billing
    in:
      - from: inventory/fips.fip_list
        as: fip_list
      - ports.port_list
    out: [usage_report]
"#,
        );
        assert_eq!(model.params, vec!["month".to_string()]);
        assert_eq!(model.nodes.len(), 3);
        let trigger = model.trigger.expect("trigger present");
        assert_eq!(
            trigger.publish.expect("publish list"),
            vec!["inventory/ports.port_list".to_string()]
        );
        assert_eq!(model.nodes[1].inputs.len(), 1);
        assert!(matches!(
            &model.nodes[1].inputs[0],
            InputEntry::Scalar { reference } if reference == "vms.vm_list"
        ));
        assert!(matches!(
            &model.nodes[2].inputs[0],
            InputEntry::Mapping { from, as_name: Some(name) }
                if from == "inventory/fips.fip_list" && name == "fip_list"
        ));
        assert!(model.nodes[1].retry.is_some());
    }

    #[test]
    fn minimal_node_and_empty_trigger_are_accepted() {
        let model = parse("nodes:\n  - name: solo\ntrigger: {}\n");
        assert_eq!(model.nodes.len(), 1);
        assert!(model.nodes[0].inputs.is_empty());
        let trigger = model.trigger.expect("explicit empty trigger");
        assert!(trigger.publish.is_none());
    }

    #[test]
    fn omitted_runtime_and_empty_in_out_are_accepted() {
        let model = parse("nodes:\n  - name: a\n    in: []\n    out: []\n    runtime: process\n");
        assert!(matches!(model.nodes[0].runtime, Some(Runtime::Process)));
    }

    // -- rejections (task 2.1 list) -------------------------------------------

    #[test]
    fn deps_key_is_rejected_naming_the_key() {
        assert_rejects(
            "deps: [a]\nnodes:\n  - name: a\n",
            "unknown-field",
            &["deps"],
        );
    }

    #[test]
    fn misspelled_key_is_rejected_naming_the_key() {
        assert_rejects(
            "nodes:\n  - name: a\n    retre: {count: 2, backoff: 5m}\n",
            "unknown-field",
            &["retre"],
        );
    }

    #[test]
    fn cron_trigger_key_is_rejected() {
        assert_rejects(
            "trigger:\n  cron: 0 5 * * *\nnodes:\n  - name: a\n",
            "unknown-field",
            &["cron"],
        );
    }

    #[test]
    fn out_entry_written_as_mapping_is_rejected() {
        assert_rejects(
            "nodes:\n  - name: a\n    out:\n      - name: usage_report\n",
            "out-entry-shape",
            &["plain names", "`name`"],
        );
    }

    /// Spec "Runtime key reserved with process-only value": omission means
    /// process, any other value is rejected as reserved-but-unimplemented.
    #[test]
    fn process_runtime_is_accepted() {
        let model = parse("nodes:\n  - name: a\n    runtime: process\n");
        assert!(matches!(
            model.nodes[0].runtime,
            Some(crate::model::Runtime::Process)
        ));
    }

    #[test]
    fn container_runtime_is_rejected_honestly() {
        assert_rejects(
            "nodes:\n  - name: a\n    runtime: container\n",
            "runtime-unsupported",
            &["container", "process", "schema change"],
        );
    }

    #[test]
    fn docker_runtime_is_rejected_too() {
        // Regression: an interim implementation accepted `docker` as a
        // "reserved value"; the spec (process-only, others rejected) and
        // IDEA.md (reserved KEY, future value `container`) both reject it.
        assert_rejects(
            "nodes:\n  - name: a\n    runtime: docker\n",
            "runtime-unsupported",
            &["docker", "process"],
        );
    }

    // -- duplicate keys classify as duplicate-key, never as syntax ----------

    #[test]
    fn duplicate_field_in_a_node_is_duplicate_key_not_syntax() {
        let violation = assert_rejects(
            "nodes:\n  - name: a\n    name: b\n",
            "duplicate-key",
            &["duplicate field", "name"],
        );
        assert!(
            !violation.message.contains("not valid YAML"),
            "valid YAML must not get the syntax hint: {}",
            violation.message
        );
    }

    #[test]
    fn duplicate_key_at_the_root_is_duplicate_key() {
        assert_rejects(
            "params: [p]\nparams: [q]\nnodes:\n  - name: a\n",
            "duplicate-key",
            &["duplicate field", "params"],
        );
    }

    // -- null means empty on every optional list -----------------------------

    #[test]
    fn null_in_and_secrets_mean_empty_like_their_siblings() {
        let model = parse("nodes:\n  - name: a\n    in: ~\n    secrets: ~\n    out: ~\n");
        assert!(model.nodes[0].inputs.is_empty());
        assert!(model.nodes[0].secrets.is_empty());
        assert!(model.nodes[0].out.is_empty());
    }

    // -- untested visitor arms: null and bool entries ------------------------

    #[test]
    fn null_and_bool_input_entries_are_rejected_teaching_the_shapes() {
        // One file per case: phase 1 reports the first error per file.
        for text in [
            "nodes:\n  - name: a\n    in: [null]\n",
            "nodes:\n  - name: a\n    in: [true]\n",
        ] {
            let violations =
                parse_pipeline("p.yaml", text).expect_err("null and bool entries are not inputs");
            assert_eq!(violations.len(), 1, "{violations:?}");
            let violation = &violations[0];
            assert_eq!(violation.rule, "input-entry-shape", "{violation:?}");
            assert!(
                violation.message.contains("node.output") || violation.message.contains("from:"),
                "must teach the two shapes: {}",
                violation.message
            );
        }
    }

    // -- rule tags cannot be hijacked from file content -----------------------

    #[test]
    fn content_cannot_hijack_the_rule_id() {
        // Without the boundary rule in extract_rule, the "[@evil]" quoted
        // inside serde's own message would become the rule id.
        assert_rejects(
            "\"[@evil] key\": 1\nnodes:\n  - name: a\n",
            "unknown-field",
            &["[@evil] key"],
        );
    }

    #[test]
    fn nested_key_with_fake_tag_cannot_forge_the_rule() {
        // Round-2 probe: a node-level key containing ": [@evil] " landed
        // inside serde's backtick-quoted field name; the prefix guard must
        // reject tags behind any quote character and keep the real key.
        let violation = assert_rejects(
            "nodes:\n  - name: a\n    \"a: [@evil] b\": x\n",
            "unknown-field",
            &["a: [@evil] b"],
        );
        assert!(
            violation.message.contains("`a: [@evil] b`"),
            "the message must name the offending key intact: {}",
            violation.message
        );
        // A bracket pair that is not even a tag must not forge an empty rule.
        assert_rejects(
            "nodes:\n  - name: a\n    \"x: [@] y\": 1\n",
            "unknown-field",
            &["x: [@] y"],
        );
    }

    // -- duplicate keys inside the hand-written maps teach "given twice" ------

    #[test]
    fn duplicate_retry_key_says_given_twice_not_not_a_key() {
        let violation = assert_rejects(
            "nodes:\n  - name: a\n    retry: {count: 1, count: 2}\n",
            "duplicate-key",
            &["count", "twice"],
        );
        assert!(
            !violation.message.contains("is not a `retry` key"),
            "a present key must not be called a non-key: {}",
            violation.message
        );
    }

    #[test]
    fn duplicate_publish_teaches_merging_into_one_list() {
        assert_rejects(
            "trigger:\n  publish: [q/a.b]\n  publish: [r/c.d]\nnodes:\n  - name: a\n",
            "duplicate-key",
            &["publish", "twice", "merge"],
        );
    }

    // -- multi-document: valid YAML, wrong file shape -------------------------

    #[test]
    fn multi_document_is_its_own_rule_not_a_syntax_claim() {
        let violation = assert_rejects(
            "nodes:\n  - name: a\n---\nnodes:\n  - name: b\n",
            "multi-document",
            &["more than one document"],
        );
        assert!(
            !violation.message.contains("not valid YAML"),
            "valid YAML must not get the syntax hint: {}",
            violation.message
        );
    }

    #[test]
    fn node_without_name_is_rejected() {
        assert_rejects("nodes:\n  - out: [x]\n", "missing-field", &["name"]);
    }

    #[test]
    fn empty_nodes_list_is_rejected() {
        assert_rejects("nodes: []\n", "empty-nodes", &["at least one node"]);
    }

    #[test]
    fn params_written_as_mapping_is_rejected() {
        assert_rejects(
            "params:\n  month: {default: 2026-11}\nnodes:\n  - name: a\n",
            "params-shape",
            &["params", "bare names"],
        );
    }

    #[test]
    fn params_entry_written_as_mapping_is_rejected() {
        assert_rejects(
            "params:\n  - month: {default: 2026-11}\nnodes:\n  - name: a\n",
            "params-shape",
            &["bare name"],
        );
    }

    #[test]
    fn scalar_publish_is_rejected_naming_the_field_as_a_list() {
        assert_rejects(
            "trigger:\n  publish: inventory/ports.port_list\nnodes:\n  - name: a\n",
            "publish-shape",
            &["publish", "LIST"],
        );
    }

    #[test]
    fn partial_retry_is_rejected() {
        assert_rejects(
            "nodes:\n  - name: a\n    retry: {count: 3}\n",
            "retry-shape",
            &["`backoff`"],
        );
    }

    #[test]
    fn retry_with_unknown_key_is_rejected_naming_it() {
        assert_rejects(
            "nodes:\n  - name: a\n    retry: {times: 2}\n",
            "retry-shape",
            &["times"],
        );
    }

    // -- the `in:` union (task 2.2) -------------------------------------------

    #[test]
    fn in_entry_both_forms_are_accepted() {
        let model = parse(
            "nodes:\n  - name: a\n    in:\n      - b.out\n      - from: b.out2\n        as: renamed\n",
        );
        assert!(
            matches!(&model.nodes[0].inputs[0], InputEntry::Scalar { reference } if reference == "b.out")
        );
        assert!(matches!(
            &model.nodes[0].inputs[1],
            InputEntry::Mapping { from, as_name: Some(name) }
                if from == "b.out2" && name == "renamed"
        ));
    }

    #[test]
    fn in_entry_sequence_value_is_rejected() {
        assert_rejects(
            "nodes:\n  - name: a\n    in:\n      - [b.out]\n",
            "input-entry-shape",
            &["node.output", "mapping"],
        );
    }

    #[test]
    fn in_entry_number_scalar_is_rejected() {
        assert_rejects(
            "nodes:\n  - name: a\n    in: [7]\n",
            "input-entry-shape",
            &["number"],
        );
    }

    #[test]
    fn in_entry_slash_scalar_is_rejected_teaching_the_mapping_form() {
        assert_rejects(
            "nodes:\n  - name: a\n    in: [inventory/fips.fip_list]\n",
            "cross-pipeline-scalar-input",
            &["from: inventory/fips.fip_list"],
        );
    }

    #[test]
    fn in_entry_mapping_without_from_is_rejected() {
        assert_rejects(
            "nodes:\n  - name: a\n    in:\n      - as: renamed\n",
            "input-entry-shape",
            &["from:"],
        );
    }

    #[test]
    fn in_entry_mapping_with_unknown_key_is_rejected_naming_it() {
        assert_rejects(
            "nodes:\n  - name: a\n    in:\n      - from: b.out\n        source: c.out\n",
            "input-entry-shape",
            &["source", "from:"],
        );
    }

    #[test]
    fn rejection_carries_file_location_from_serde_norway() {
        // The offending scalar sits on line 5; the Violation must keep a
        // serde_norway Location.
        let violation = assert_rejects(
            "nodes:\n  - name: a\n    in:\n      - b.out\n      - inventory/fips.fip_list\n",
            "cross-pipeline-scalar-input",
            &[],
        );
        let (line, column) = violation.location.expect("parse errors carry a location");
        assert_eq!(line, 5);
        assert!(column > 0);
    }

    #[test]
    fn unknown_field_rejection_carries_location() {
        let violation = assert_rejects(
            "nodes:\n  - name: a\n    deps: []\n",
            "unknown-field",
            &["deps"],
        );
        assert!(
            violation.location.is_some(),
            "unknown-field must carry line/column"
        );
    }
}
