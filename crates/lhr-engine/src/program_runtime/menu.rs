//! An invocation identity for synchronous script menus split over host frames.
//! A new call at the same PC, even on the same actor, gets a different ticket.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, CProgram};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ScriptMenuKind {
    Garage,
    GunShop,
}

#[derive(Debug)]
struct Caller {
    kind: ScriptMenuKind,
    owner: Option<ActorReferenceId>,
    pc: u32,
}

#[derive(Clone, Debug)]
pub struct ScriptMenuTicket(Arc<Caller>);

impl PartialEq for ScriptMenuTicket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for ScriptMenuTicket {}

impl ScriptMenuTicket {
    pub(super) fn new(kind: ScriptMenuKind, owner: Option<ActorReferenceId>, pc: u32) -> Self {
        Self(Arc::new(Caller { kind, owner, pc }))
    }

    pub fn owner(&self) -> Option<ActorReferenceId> {
        self.0.owner
    }

    pub fn pc(&self) -> u32 {
        self.0.pc
    }

    pub(super) fn matches(&self, opcode: u32, owner: Option<ActorReferenceId>, pc: u32) -> bool {
        self.owner() == owner
            && self.pc() == pc
            && matches!(
                (self.0.kind, opcode),
                (ScriptMenuKind::Garage, 94) | (ScriptMenuKind::GunShop, 98)
            )
    }
}

impl CProgram {
    pub(crate) fn script_menu_ticket(&self) -> Option<&ScriptMenuTicket> {
        self.runtime()?.fields.flags.script_menu.as_ref()
    }
}
