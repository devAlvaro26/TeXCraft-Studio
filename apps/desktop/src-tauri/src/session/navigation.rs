mod texlab;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use super::{Failure, Session};
use crate::build::{Output, Target, synctex};

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Request {
    Forward {
        pdf_id: u32,
        document_id: u32,
        line: u32,
    },
    Reverse {
        pdf_id: u32,
        page: u32,
        x: f64,
        y: f64,
    },
    Labels {
        document_id: u32,
        action: LabelAction,
        line: u32,
        character: u32,
        buffers: Vec<(u32, String)>,
        trust: bool,
    },
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LabelAction {
    Complete,
    Definition,
}

#[derive(Debug)]
pub(crate) enum Match {
    Page {
        page: u32,
        x: f64,
        y: f64,
    },
    Source {
        path: PathBuf,
        line: u32,
        character: u32,
    },
    Labels(Vec<String>),
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Destination {
    Page {
        page: u32,
        x: f64,
        y: f64,
    },
    Source {
        target: Target,
        line: u32,
        character: u32,
    },
    Labels {
        labels: Vec<String>,
    },
}

enum Operation {
    Sync(Arc<Output>, synctex::Query),
    Labels(texlab::Query),
}

pub struct Task {
    root: PathBuf,
    main: PathBuf,
    canceled: Arc<AtomicBool>,
    operation: Operation,
}

impl Task {
    pub fn run(&self) -> Result<Match, Failure> {
        if self.canceled.load(Ordering::Acquire) {
            return Err(Failure::stale());
        }
        match &self.operation {
            Operation::Sync(out, query) => out.locate(query, &self.canceled),
            Operation::Labels(query) => query.run(&self.root, &self.canceled),
        }
    }
}

impl Session {
    pub fn cancel_navigation(&self) {
        self.navigation.store(true, Ordering::Release);
    }

    pub fn navigate(&mut self, workspace: u32, request: Request) -> Result<Task, Failure> {
        self.check(Some(workspace))?;
        let operation = match request {
            Request::Forward {
                pdf_id,
                document_id,
                line,
            } => {
                let output = self.builds.current_output(pdf_id)?;
                let open = self.checked_file(document_id)?;
                if line == 0 || line as usize > open.file.document().text().split('\n').count() {
                    return Err(Failure::stale());
                }
                let path = open.file.path().to_owned();
                Operation::Sync(output, synctex::Query::Source { path, line })
            }
            Request::Reverse { pdf_id, page, x, y } => {
                let point = texcraft_core::PdfPoint::new(page, x, y).ok_or_else(Failure::stale)?;
                Operation::Sync(
                    self.builds.current_output(pdf_id)?,
                    synctex::Query::Page(point),
                )
            }
            Request::Labels {
                document_id,
                action,
                line,
                character,
                buffers,
                trust,
            } => {
                if !trust {
                    return Err(Failure::new(
                        "trust",
                        "Confirm that you trust this workspace before using TexLab.",
                    ));
                }
                let active = self.checked_file(document_id)?.file.path().to_owned();
                let mut documents = BTreeMap::new();
                for (id, text) in buffers {
                    let path = self.checked_file(id)?.file.path().to_owned();
                    if documents.insert(path, text).is_some() {
                        return Err(Failure::stale());
                    }
                }
                if documents.len() != self.documents.len() {
                    return Err(Failure::stale());
                }
                let source = documents.get(&active).ok_or_else(Failure::stale)?;
                if !texlab::valid_position(source, line, character) {
                    return Err(Failure::stale());
                }
                Operation::Labels(texlab::Query {
                    active,
                    action,
                    line,
                    character,
                    documents,
                })
            }
        };
        let (root, main) = match &operation {
            Operation::Sync(output, _) => (output.root.clone(), output.main.clone()),
            Operation::Labels(query) => {
                let root = match &self.project {
                    Some(project) => project.root.clone(),
                    None => query.active.parent().ok_or_else(Failure::stale)?.to_owned(),
                };
                (root, query.active.clone())
            }
        };
        self.cancel_navigation();
        self.navigation = Arc::default();
        Ok(Task {
            root,
            main,
            canceled: self.navigation.clone(),
            operation,
        })
    }

    pub fn destination(&self, task: &Task, hit: Match) -> Result<Destination, Failure> {
        if task.canceled.load(Ordering::Acquire) || !Arc::ptr_eq(&task.canceled, &self.navigation) {
            return Err(Failure::stale());
        }
        if let Operation::Sync(output, _) = &task.operation {
            self.builds.current_output(output.id)?;
        }
        match hit {
            Match::Page { page, x, y } => Ok(Destination::Page { page, x, y }),
            Match::Labels(labels) => Ok(Destination::Labels { labels }),
            Match::Source {
                path,
                line,
                character,
            } => {
                let target = Target::resolve(&task.root, &task.main, &path, self.project.as_ref())
                    .ok_or_else(|| {
                        Failure::new(
                            "target",
                            "The matching source is outside the open workspace or is not indexed.",
                        )
                    })?;
                Ok(Destination::Source {
                    target,
                    line,
                    character,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests;
