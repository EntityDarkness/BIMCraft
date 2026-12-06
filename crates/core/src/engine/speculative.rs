//! Optimistic command preparation: a worker produces a validated candidate, the live session
//! publishes it only against the exact base it was checked with. No worker holds the document.
use std::collections::BTreeSet;

use super::*;

pub struct Edit {
    command: &'static Command,
    params: Value,
    context: MadeIn,
    identity: Arc<()>,
    resets: usize,
    base: Arc<Model>,
    verified: bool,
    prior: Option<Proposal>,
}

pub struct Prepared {
    input: Edit,
    result: Result<Proposal, String>,
}

struct Proposal {
    base: Arc<Model>,
    model: Arc<Model>,
    existing: BTreeSet<Id>,
    created: Vec<Id>,
    settings: bool,
    result: Value,
    step: Option<Step>,
}

pub enum Commit {
    Done(Result<Value, String>),
    Retry(Edit),
}

/// Limit background execution to built-in, model-only commands with no external I/O or session
/// transitions. Other commands keep their normal path until explicitly audited.
pub fn start(session: &Session, name: &str, params: &Value) -> Option<Edit> {
    let command = find(name)?;
    if !matches!(command.id, "move" | "wall" | "modify" | "rotate" | "mirror") || command.files != Files::None || !eligible(session) {
        return None;
    }
    Some(Edit {
        command,
        params: params.clone(),
        context: session.made_in(),
        identity: Arc::clone(&session.identity),
        resets: session.resets,
        base: Arc::clone(&session.model),
        verified: verified(session),
        prior: None,
    })
}

fn eligible(s: &Session) -> bool {
    s.read_only.is_none() && s.author.is_none() && !s.dry_run && !s.no_files && s.group_edit.is_none() && s.group_fix.is_none()
}

fn verified(s: &Session) -> bool {
    s.verified.as_ref().is_some_and(|model| Arc::ptr_eq(model, &s.model))
}

const CONFLICT: &str = "the edit conflicts with another change; review the model and retry";

/// No I/O and no access to the live session. Validation and derived edits (joins, constraints,
/// hosted components) run through the same command path as an interactive edit.
pub fn calculate(mut input: Edit) -> Prepared {
    let result = calculate_edit(&mut input);
    Prepared { input, result }
}

fn calculate_edit(input: &mut Edit) -> Result<Proposal, String> {
    if let Some(prior) = &input.prior {
        if prior.settings || !input.base.same_settings(&prior.base) {
            return Err(CONFLICT.into());
        }
        // Check the original write set before replaying. Revision catches a changed-and-restored
        // value where possible; GUID identity prevents a reused numeric ID from becoming a target.
        for &id in &prior.existing {
            let a = &prior.base.elements;
            let b = &input.base.elements;
            if a.guid(id) != b.guid(id) || a.revision(id) != b.revision(id) || a.get(id) != b.get(id) {
                return Err(CONFLICT.into());
            }
        }
    }

    let mut trial = Session::new();
    trial.preparing_on_worker = true;
    trial.model = Arc::clone(&input.base);
    trial.verified = input.verified.then(|| Arc::clone(&input.base));
    trial.make_in(input.context.clone());
    let result = trial.execute_found(input.command, &input.params)?;
    if trial.made_in() != input.context {
        return Err("this edit changes session state and cannot be prepared in the background".into());
    }
    let (changed, settings) = trial.model.diff(&input.base);
    let existing: BTreeSet<_> = changed.iter().copied().filter(|id| input.base.elements.contains_key(*id)).collect();
    let created = changed.difference(&existing).copied().collect();
    let step = trial.undo.pop().map(|(step, _)| step);
    if step.is_none() && !Arc::ptr_eq(&trial.model, &input.base) {
        return Err("the background edit did not produce an undo step".into());
    }
    let next = Proposal { base: Arc::clone(&input.base), model: trial.model, existing, created, settings, result, step };

    if let Some(prior) = &input.prior {
        // Re-run the domain logic on the new base, including all spatial and other reads.
        // Never “merge” raw Arc contents; newly affected neighbours and changed geometry
        // from the same command are conflicts, not permission to overwrite additional work.
        if next.settings
            || prior.existing != next.existing
            || prior.created.len() != next.created.len()
            || prior.created.iter().zip(&next.created).any(|(a, b)| prior.model.elements.get(*a) != next.model.elements.get(*b))
            || (!next.created.is_empty() && input.command.id != "wall")
            || (next.created.is_empty() && prior.result != next.result)
            || prior.existing.iter().any(|id| {
                prior.model.elements.get(*id) != next.model.elements.get(*id)
                    || prior.model.elements.guid(*id) != next.model.elements.guid(*id)
            })
        {
            return Err(CONFLICT.into());
        }
    }
    Ok(next)
}

/// Only called on the publisher thread. No validation, model scans or blocking locks run here.
/// A candidate made on an older snapshot goes back to a worker; its original effects are kept
/// for comparison no matter how often it has to replan. The frontend caps retries.
pub fn publish(session: &mut Session, ready: Prepared) -> Commit {
    let Prepared { mut input, result } = ready;
    if !eligible(session)
        || !Arc::ptr_eq(&session.identity, &input.identity)
        || session.resets != input.resets
        || session.model.uid != input.base.uid
        || session.made_in() != input.context
    {
        return Commit::Done(Err("the active project or editing context changed; retry the edit".into()));
    }
    let proposal = match result {
        Ok(proposal) => proposal,
        Err(error) => return Commit::Done(Err(error)),
    };
    if !Arc::ptr_eq(&session.model, &input.base) {
        if input.prior.is_none() {
            input.prior = Some(proposal);
        }
        input.base = Arc::clone(&session.model);
        input.verified = verified(session);
        return Commit::Retry(input);
    }
    if let Some(step) = proposal.step {
        let step = session.stamped(step);
        // Keep the entire pre-commit snapshot for normal undo. It contains every unrelated
        // edit already published, including ones that completed while this request calculated.
        let before = std::mem::replace(&mut session.model, proposal.model);
        session.verified = Some(Arc::clone(&session.model));
        before.derived.forget_if_idle();
        session.undo.push((step, before));
        if session.undo.len() > UNDO_LIMIT {
            session.undo.remove(0);
            session.dropped += 1;
        }
        session.redo.clear();
    }
    Commit::Done(Ok(proposal.result))
}
