use crate::{Document, Result, WorkItem, WorkStatus, project_relative};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::{self, Read}, path::Path};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEvidence {
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffEvidence {
    pub work: String,
    pub files: Vec<FileEvidence>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceReview {
    pub files: Vec<FileEvidence>,
    pub handoffs: Vec<HandoffEvidence>,
    pub reviewed_by: Option<String>,
    pub review_notes: String,
    pub refreshed_by: String,
    pub reason: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum EvidenceIssueReason {
    Changed,
    Missing,
    Unavailable,
    AwaitingReview,
    DifferentVersion,
}

#[derive(Clone, Serialize)]
pub struct EvidenceIssue {
    pub work: String,
    pub path: String,
    reason: EvidenceIssueReason,
}

impl EvidenceIssue {
    pub fn message(&self) -> String {
        let reason = match self.reason {
            EvidenceIssueReason::Changed => "changed since submission",
            EvidenceIssueReason::Missing => "is missing",
            EvidenceIssueReason::Unavailable => "is unavailable as a project file",
            EvidenceIssueReason::AwaitingReview => "is waiting for acceptance",
            EvidenceIssueReason::DifferentVersion => "has a different accepted version than the downstream submission",
        };
        format!("work '{}' evidence '{}' {reason}", self.work, self.path)
    }
}

fn hash_file(project: &Path, location: &str) -> io::Result<String> {
    let relative = project_relative(location).map_err(|_| io::Error::other("expected a project-relative file path"))?;
    if location.contains(':') {
        return Err(io::Error::other("expected a project-relative file path"));
    }

    let root = fs::canonicalize(project)?;
    let path = fs::canonicalize(root.join(relative))?;
    if path.starts_with(&root) == false || fs::metadata(&path)?.is_file() == false {
        return Err(io::Error::other("expected a regular file inside the project"));
    }

    let mut file = fs::File::open(&path)?;
    let mut digest = Sha256::new();
    let mut bytes = [0; 16_384];
    loop {
        let read = file.read(&mut bytes)?;
        if read == 0 {
            break;
        }
        digest.update(&bytes[..read]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

pub(crate) fn fingerprint_evidence_files(project: &Path, paths: Vec<String>) -> Result<Vec<FileEvidence>> {
    let mut paths_seen = HashSet::new();
    let mut files = Vec::new();
    for path in paths {
        let path = path.replace('\\', "/");
        let sha256 = hash_file(project, &path).map_err(|error| format!("Cannot bind evidence file '{path}': {error}"))?;
        if paths_seen.insert(path.clone()) == false {
            return Err(format!("Evidence file '{path}' is listed more than once").into());
        }
        files.push(FileEvidence { path, sha256 });
    }
    Ok(files)
}

impl WorkItem {
    fn evidence_issue(&self, file: &FileEvidence, reason: EvidenceIssueReason) -> EvidenceIssue {
        EvidenceIssue { work: self.id.clone(), path: file.path.clone(), reason }
    }

    pub(crate) fn file_evidence_issues(&self, project: &Path) -> Vec<EvidenceIssue> {
        self.evidence_files.iter().filter_map(|file| {
            let reason = match hash_file(project, &file.path) {
                Ok(hash) if hash == file.sha256 => return None,
                Ok(_) => EvidenceIssueReason::Changed,
                Err(error) if error.kind() == io::ErrorKind::NotFound => EvidenceIssueReason::Missing,
                Err(_) => EvidenceIssueReason::Unavailable,
            };
            Some(self.evidence_issue(file, reason))
        }).collect()
    }

    pub(crate) fn changed_handoff_versions(&self, current: &[HandoffEvidence]) -> Vec<EvidenceIssue> {
        self.handoff_evidence.iter().flat_map(|prior| {
            let now = current.iter().find(|handoff| handoff.work == prior.work);
            prior.files.iter().filter_map(move |file| {
                if now.is_some_and(|handoff| handoff.files.contains(file)) {
                    return None;
                }
                Some(EvidenceIssue { work: prior.work.clone(), path: file.path.clone(), reason: EvidenceIssueReason::DifferentVersion })
            })
        }).collect()
    }
}

impl Document {
    fn evidence_predecessors(&self, item: &WorkItem) -> Vec<&WorkItem> {
        let mut seen = HashSet::new();
        let mut ordered = Vec::new();
        let mut queue = self.dependencies(item).0;
        while let Some(predecessor) = queue.pop() {
            if seen.insert(predecessor.id.as_str()) == false {
                continue;
            }
            queue.extend(self.dependencies(predecessor).0);
            if predecessor.evidence_files.is_empty() == false {
                ordered.push(predecessor);
            }
        }
        ordered.sort_by_key(|item| item.id.as_str());
        ordered
    }

    pub(crate) fn current_handoff_evidence(&self, item: &WorkItem) -> Vec<HandoffEvidence> {
        self.evidence_predecessors(item).into_iter().filter(|item| item.status == WorkStatus::Accepted).map(|item| {
            HandoffEvidence { work: item.id.clone(), files: item.evidence_files.clone() }
        }).collect()
    }

    pub(crate) fn upstream_evidence_issues(&self, project: &Path, item: &WorkItem) -> Vec<EvidenceIssue> {
        let mut issues = Vec::new();
        let mut queue = self.dependencies(item).0;
        let mut seen = HashSet::new();
        while let Some(predecessor) = queue.pop() {
            if seen.insert(predecessor.id.as_str()) == false {
                continue;
            }
            queue.extend(self.dependencies(predecessor).0);
            if predecessor.status == WorkStatus::Accepted {
                issues.extend(predecessor.file_evidence_issues(project));
                if predecessor.handoff_evidence.is_empty() == false {
                    let current = self.current_handoff_evidence(predecessor);
                    issues.extend(predecessor.changed_handoff_versions(&current));
                }
            } else {
                issues.extend(predecessor.evidence_files.iter().map(|file| predecessor.evidence_issue(file, EvidenceIssueReason::AwaitingReview)));
                // A re-review of derived work must also hold its consumers, even without its own versioned file.
                let archived = predecessor.prior_evidence_reviews.last();
                if predecessor.evidence_files.is_empty() && archived.is_some() {
                    issues.extend(predecessor.handoff_evidence.iter().flat_map(|handoff| handoff.files.iter()).map(|file| {
                        predecessor.evidence_issue(file, EvidenceIssueReason::AwaitingReview)
                    }));
                }
            }
        }
        issues.sort_by(|left, right| (&left.work, &left.path, left.reason as u8).cmp(&(&right.work, &right.path, right.reason as u8)));
        issues.dedup_by(|left, right| left.work == right.work && left.path == right.path && left.reason == right.reason);
        issues
    }

    pub fn evidence_blockers(&self, project: &Path, item: &WorkItem) -> Vec<EvidenceIssue> {
        let mut issues = self.upstream_evidence_issues(project, item);
        if issues.is_empty() && item.status != WorkStatus::Open && item.handoff_evidence.is_empty() == false {
            let current = self.current_handoff_evidence(item);
            issues.extend(item.changed_handoff_versions(&current));
        }
        issues
    }

    pub fn refresh_work_evidence(&mut self, project: &Path, id: &str, by: &str, note: String) -> Result<()> {
        let index = self.work_index(id)?;
        let item = &self.work[index];
        if item.status != WorkStatus::Accepted {
            return Err(format!("Work item '{id}' must be accepted before refreshing evidence").into());
        }
        if let Some(goal) = &item.goal {
            if self.goal(goal)?.status == crate::GoalStatus::Closed {
                return Err(format!("Goal '{goal}' is closed").into());
            }
        }

        self.work_review_authority(item, by)?;
        crate::required_text("Evidence refresh reason", &note)?;
        let mut blockers = self.blockers(item);
        blockers.extend(self.upstream_evidence_issues(project, item).iter().map(EvidenceIssue::message));
        if blockers.is_empty() == false {
            return Err(format!("Cannot refresh work '{id}' while it waits for {}", blockers.join(", ")).into());
        }

        let current = self.current_handoff_evidence(item);
        let files = fingerprint_evidence_files(project, item.evidence_files.iter().map(|file| file.path.clone()).collect())?;
        if files == item.evidence_files && item.changed_handoff_versions(&current).is_empty() {
            return Err(format!("Work item '{id}' already has current evidence").into());
        }

        self.invalidate_work_verifications(index);
        let item = &mut self.work[index];
        item.prior_evidence_reviews.push(EvidenceReview {
            files: std::mem::replace(&mut item.evidence_files, files),
            handoffs: std::mem::replace(&mut item.handoff_evidence, current),
            reviewed_by: item.reviewed_by.take(),
            review_notes: std::mem::take(&mut item.review_notes),
            refreshed_by: by.to_owned(),
            reason: note,
        });
        item.status = WorkStatus::Submitted;
        Ok(())
    }
}
