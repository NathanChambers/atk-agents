use atk_agents::{Result, session_dir};
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Recording {
    file: File,
    sequence: usize,
}

impl Recording {
    pub fn create(project: &Path, session: &str) -> Result<Self> {
        session_dir(project, session)?;
        let directory = project.join(".team").join("recordings").join(session);
        fs::create_dir_all(&directory)?;
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = directory.join(format!("{timestamp}-{}.jsonl", std::process::id()));
        let file = OpenOptions::new().write(true).create_new(true).open(&path)?;
        let mut recording = Self { file, sequence: 0 };
        recording.write(&json!({"type":"start","version":1,"session":session}))?;
        eprintln!("Debug recording: {}", path.display());
        Ok(recording)
    }

    pub fn begin(&mut self, name: &str, arguments: &Value) -> Result<()> {
        self.sequence += 1;
        self.write(&json!({"type":"request","sequence":self.sequence,"tool":name,"arguments":arguments}))
    }

    pub fn finish(&mut self, reply: &Value, revisions: [Option<u64>; 2]) -> Result<()> {
        self.write(&json!({"type":"reply","sequence":self.sequence,"reply":reply,"revision_before":revisions[0],"revision_after":revisions[1]}))
    }

    fn write(&mut self, event: &Value) -> Result<()> {
        writeln!(self.file, "{event}")?;
        self.file.sync_data()?;
        Ok(())
    }
}

pub fn replay(path: &Path, mut output: impl Write) -> Result<()> {
    let file = File::open(path)?;
    let mut lines = BufReader::new(file).lines();
    let first = lines.next().ok_or("Recording is empty")??;
    let start: Value = serde_json::from_str(&first)?;
    if start["type"] != "start" || start["version"] != 1 {
        return Err("Unsupported atk-agents debug recording".into());
    }

    writeln!(output, "{start}")?;
    for line in lines {
        let event: Value = serde_json::from_str(&line?)?;
        writeln!(output, "{event}")?;
    }
    Ok(())
}
