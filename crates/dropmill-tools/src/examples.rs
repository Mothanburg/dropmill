//! Non-media fixtures exercise registration, probing, planning and both commit models.

use super::*;
use std::{fs, io::Write};

const TEXT: InputSpec = InputSpec {
    extensions: &["txt"],
    ffmpeg: false,
    preview: false,
    probe: |f, _, _, _| {
        fs::read_to_string(&f.path)?;
        Ok(None)
    },
};

#[derive(Debug)]
struct Join;

#[derive(Debug)]
struct Upper;

const BASE: Definition = Definition {
    id: "text-join",
    title_key: "tools.text_join.title",
    icon: "file-text",
    description_key: "tools.text_join.description",
    action_key: "tools.text_join.action",
    category: Category::Text,
    model: ExecutionModel::Reduce,
    extension: "txt",
    input_spec: TEXT,
    parameter_spec: &[],
    table_spec: &[Column::Name, Column::Bytes, Column::Status],
    optional: &[],
    compile: |_| Ok(Arc::new(Join)),
    result_summary: |_, n| n.to_string(),
};

pub const JOIN: Tool = Tool(&BASE);
pub const UPPER: Tool = Tool(&Definition {
    id: "text-uppercase",
    title_key: "tools.text_uppercase.title",
    action_key: "tools.text_uppercase.action",
    model: ExecutionModel::Map,
    compile: |_| Ok(Arc::new(Upper)),
    ..BASE
});

impl Recipe for Join {
    fn plan(&self, _: &mut ExecutionPlan, _: &Task) -> Result<()> {
        Ok(())
    }

    fn execute(
        &self,
        p: &ExecutionPlan,
        _: usize,
        t: &Task,
        _: &Path,
        out: &mut tempfile::NamedTempFile,
    ) -> Result<()> {
        for (i, item) in p.items.iter().enumerate() {
            t.cancel.check()?;
            t.phase(Some(i), Phase::Joining);
            out.write_all(&fs::read(&item.source.input.path)?)?;
        }
        Ok(())
    }
}

impl Recipe for Upper {
    fn plan(&self, _: &mut ExecutionPlan, _: &Task) -> Result<()> {
        Ok(())
    }

    fn execute(
        &self,
        p: &ExecutionPlan,
        i: usize,
        t: &Task,
        _: &Path,
        out: &mut tempfile::NamedTempFile,
    ) -> Result<()> {
        t.phase(Some(i), Phase::Converting);
        out.write_all(
            fs::read_to_string(&p.items[i].source.input.path)?
                .to_uppercase()
                .as_bytes(),
        )?;
        Ok(())
    }
}

#[test]
fn text_tools_use_registry_without_media_options() {
    let task = Task::new(|_| {});
    let dir = tempfile::tempdir().unwrap();
    let paths = [dir.path().join("a.txt"), dir.path().join("b.txt")];
    for (file, text) in paths.iter().zip(["hello", "world"]) {
        fs::write(file, text).unwrap();
    }
    for tool in TOOLS.iter().filter(|t| t.0.category == Category::Text) {
        let mut inputs = Inputs::default();
        inputs
            .append(
                &paths,
                tool.0.input_spec.extensions,
                false,
                false,
                &task.cancel,
            )
            .unwrap();
        let s = Settings::new(*tool);
        let p = plan(
            &inputs,
            &probe(&inputs.files, &s, &task).unwrap(),
            &s,
            &task,
        )
        .unwrap();
        assert!(p.options.is_empty());
        let r = p.execute(&task).unwrap();
        let actual: Vec<_> = r
            .results
            .iter()
            .map(|o| fs::read_to_string(o.output.as_ref().unwrap()).unwrap())
            .collect();
        assert_eq!(
            actual,
            if tool.map() {
                vec!["HELLO", "WORLD"]
            } else {
                vec!["helloworld"]
            }
        );
    }
    assert!(TOOLS.contains(&JOIN) && TOOLS.contains(&UPPER));
}
