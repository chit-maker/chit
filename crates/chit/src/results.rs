//! Results as data, for front ends: the plan of a compile (`chit explain
//! --format json`) and the whole of a compile, its bytes, preview,
//! problems and plan together (`chit compile --format json`). One shape for
//! the command, the library, Python and the browser build, its fields in
//! the order `docs/sdk/results.md` gives them.

use base64::Engine;
use serde_json::Value;

use crate::plan::Step;
use crate::{Output, Printer};

/// `s` as a JSON string.
fn text(s: &str) -> String {
    Value::from(s).to_string()
}

impl Step {
    /// The step as a JSON object: `how`, `what`, `why` (the sentence
    /// `chit explain` prints), `kind`, `reasons` (each a `code` and its
    /// `text`), and the `file`, `line` and `column` it was written at, as a
    /// problem gives them (line 0 when not known).
    pub fn to_json(&self) -> String {
        let reasons: Vec<String> = self
            .reasons
            .iter()
            .map(|r| {
                format!(
                    "{{\"code\":{},\"text\":{}}}",
                    text(r.cause.code),
                    text(&r.text)
                )
            })
            .collect();
        let file = self
            .at
            .file
            .as_deref()
            .map_or_else(|| "null".to_owned(), |f| text(&crate::diag::printable(f)));
        format!(
            "{{\"how\":{},\"what\":{},\"why\":{},\"kind\":{},\"reasons\":[{}],\"file\":{file},\"line\":{},\"column\":{}}}",
            text(self.how),
            text(&self.what),
            text(&self.why()),
            text(self.kind),
            reasons.join(","),
            self.at.line,
            self.at.col,
        )
    }
}

/// A plan as `chit explain --format json` gives it: `{ "version", "plan" }`,
/// `plan` being each step as [`Step::to_json`] gives it.
pub fn plan(steps: &[Step]) -> String {
    let steps: Vec<String> = steps.iter().map(Step::to_json).collect();
    format!(
        "{{\"version\":{},\"plan\":[{}]}}",
        text(crate::VERSION),
        steps.join(",")
    )
}

/// A compile's whole result as one JSON object, as `chit compile --format
/// json` writes it: `version`, `bytes` and `png` (each base64), `problems`
/// and `plan`, `refused` and `asked`. `problems` and `plan` are the JSON
/// of each problem and step, as [`crate::diag::Diag::to_json`] and
/// [`Step::to_json`] give them.
pub fn compiled(
    bytes: &[u8],
    png: &[u8],
    problems: &[String],
    plan: &[String],
    refused: bool,
    asked: &[usize],
) -> String {
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let asked: Vec<String> = asked.iter().map(usize::to_string).collect();
    format!(
        "{{\"version\":{},\"bytes\":\"{}\",\"png\":\"{}\",\"problems\":[{}],\"plan\":[{}],\"refused\":{refused},\"asked\":[{}]}}",
        text(crate::VERSION),
        b64(bytes),
        b64(png),
        problems.join(","),
        plan.join(","),
        asked.join(","),
    )
}

impl Output {
    /// The preview PNG of the bytes, on `printer`, as `chit preview` draws them.
    pub fn png(&self, printer: &Printer) -> Vec<u8> {
        crate::preview::read(&self.bytes, printer).png()
    }

    /// Everything as one JSON object ([`compiled`]), the preview drawn on `printer`.
    pub fn to_json(&self, printer: &Printer) -> String {
        let problems: Vec<String> = self.diags.iter().map(crate::diag::Diag::to_json).collect();
        let plan: Vec<String> = self.plan.iter().map(Step::to_json).collect();
        compiled(
            &self.bytes,
            &self.png(printer),
            &problems,
            &plan,
            self.refused,
            &self.asked,
        )
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine;

    use crate::{compile, Options};

    fn json(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn a_step_says_how_why_and_where() {
        let out = compile("Tea\n{italic}Cake{/italic}\n", &Options::default());
        assert_eq!(
            json(&out.plan[1].to_json()),
            serde_json::json!({
                "how": "raster", "what": "Cake", "why": "italic", "kind": "text",
                "reasons": [{ "code": "italic", "text": "italic" }],
                "file": null, "line": 2, "column": 1,
            })
        );
    }

    #[test]
    fn the_plan_and_the_whole_result() {
        let opts = Options {
            file_name: Some("menu.chit".into()),
            ..Options::default()
        };
        let out = compile("Tea\n{nope}\n", &opts);
        let plan = json(&super::plan(&out.plan));
        assert_eq!(plan["version"], crate::VERSION);
        assert_eq!(plan["plan"][0]["file"], "menu.chit");
        let all = json(&out.to_json(&opts.printer));
        assert_eq!(all.as_object().unwrap().len(), 7);
        assert_eq!(all["plan"], plan["plan"]);
        assert_eq!(all["problems"][0]["name"], "unknown-tag");
        assert_eq!(all["refused"], false);
        assert_eq!(all["asked"], serde_json::json!([]));
        let b64 = |v: &serde_json::Value| {
            base64::engine::general_purpose::STANDARD
                .decode(v.as_str().unwrap())
                .unwrap()
        };
        assert_eq!(b64(&all["bytes"]), out.bytes);
        assert_eq!(b64(&all["png"]), out.png(&opts.printer));
    }
}
