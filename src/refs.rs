//! Naming rules centralized in one module (design D-8): the identifier
//! grammar, the `node.output` / `pipeline/node.output` reference shapes, and
//! the env-safety predicates. The later runner injects env using the same
//! helpers `validate` checked — one place where the frozen node runtime
//! contract and the schema meet.

/// One rule for node, output, param, secret, and pipeline names: a name must
/// be safe as a path component, an environment variable name, and a segment
/// of a `node.output` reference.
pub const IDENTIFIER_GRAMMAR: &str = "[A-Za-z_][A-Za-z0-9_]*";

pub fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A same-pipeline reference `node.output`, split on its single dot
/// (segments are grammar-checked separately).
#[derive(Debug, PartialEq, Eq)]
pub struct NodeOutput<'a> {
    pub node: &'a str,
    pub output: &'a str,
}

pub fn parse_node_output(reference: &str) -> Option<NodeOutput<'_>> {
    let mut segments = reference.split('.');
    let node = segments.next()?;
    let output = segments.next()?;
    if segments.next().is_some() {
        return None; // more than one dot is not a `node.output`
    }
    Some(NodeOutput { node, output })
}

/// A fully qualified reference `pipeline/node.output`, split on its first
/// slash and then on the single dot of `node.output`.
#[derive(Debug, PartialEq, Eq)]
pub struct Qualified<'a> {
    pub pipeline: &'a str,
    pub node: &'a str,
    pub output: &'a str,
}

pub fn parse_qualified(reference: &str) -> Option<Qualified<'_>> {
    let (pipeline, rest) = reference.split_once('/')?;
    if rest.contains('/') {
        return None; // exactly one slash: pipeline/node.output
    }
    let NodeOutput { node, output } = parse_node_output(rest)?;
    Some(Qualified {
        pipeline,
        node,
        output,
    })
}

/// The engine injects the input/output directories as `$IN` and `$OUT`;
/// nothing else may use those names.
pub fn is_engine_env_name(name: &str) -> bool {
    name == "IN" || name == "OUT"
}

/// Params arrive as `OCTO_PARAM_<name>`; the whole `OCTO_` namespace is the engine's.
pub fn is_engine_prefixed(name: &str) -> bool {
    name.starts_with("OCTO_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_grammar_accepts_and_rejects() {
        for good in ["vms", "_private", "vm_list", "A1", "_", "billing2", "as"] {
            // `as` is a Rust/YAML keyword but a grammar-valid identifier.
            assert!(is_identifier(good), "{good} must be a valid identifier");
        }
        for bad in [
            "fetch-vms",       // kebab-case: dashes break path/env/reference use
            "openstack.usage", // a dot would break pipeline/node.output grammar
            "2fa",             // leading digit
            "",
            "a b",
            "a.b",
            "a-b",
            "ünïcode",
            "trailing-dash-",
        ] {
            assert!(!is_identifier(bad), "{bad} must be rejected");
        }
    }

    #[test]
    fn dotted_reference_splits_correctly() {
        assert_eq!(
            parse_node_output("vms.vm_list"),
            Some(NodeOutput {
                node: "vms",
                output: "vm_list"
            })
        );
        assert_eq!(
            parse_node_output("vms"),
            None,
            "a bare name is not node.output"
        );
        assert_eq!(
            parse_node_output("a.b.c"),
            None,
            "two dots are not node.output"
        );
    }

    #[test]
    fn qualified_reference_splits_correctly() {
        assert_eq!(
            parse_qualified("inventory/fips.fip_list"),
            Some(Qualified {
                pipeline: "inventory",
                node: "fips",
                output: "fip_list"
            })
        );
        assert_eq!(parse_qualified("ports.port_list"), None, "slash required");
        assert_eq!(parse_qualified("a/b/c.d"), None, "one slash only");
        assert_eq!(
            parse_qualified("inventory/fips"),
            None,
            "node.output required"
        );
    }

    #[test]
    fn as_value_must_match_the_grammar() {
        assert!(is_identifier("fip_list"));
        assert!(
            !is_identifier("fetch-me"),
            "`as: fetch-me` must be rejected"
        );
    }

    #[test]
    fn env_safety_predicates() {
        assert!(
            is_engine_prefixed("OCTO_PARAM_month"),
            "OCTO_ prefix flagged"
        );
        assert!(!is_engine_prefixed("month"));
        assert!(is_engine_env_name("IN"));
        assert!(is_engine_env_name("OUT"));
        assert!(!is_engine_env_name("month"));
    }
}
