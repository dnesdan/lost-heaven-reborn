use super::*;

#[test]
fn gun_shop_requires_a_real_menu_owner_when_the_player_exists() {
    let mut memory = Memory::default();
    memory.entity_world.inventory_player = Some(ActorReferenceId::from_existing(1));
    let mut p = program(b"gunshop_menu", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let error = p
        .call_owned_process(5, &mut DispatchBudget::new(1).unwrap(), &mut memory)
        .unwrap_err();
    assert!(format!("{error:?}").contains("gun shop script owner unavailable"));
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 0);
    assert_eq!(runtime.fields.command_time, 5);
    assert!(p.script_menu_ticket().is_none());
    p.discard_runtime_host().unwrap();
}

#[derive(Default)]
struct MenuHost {
    player: Option<ActorReferenceId>,
    opened: Vec<ScriptMenuTicket>,
    returned: Option<ScriptMenuTicket>,
}

impl RuntimeBackend for MenuHost {
    fn script_player(&self) -> Result<Option<ActorReferenceId>, RuntimeError> {
        Ok(self.player)
    }

    fn script_gun_shop(&mut self, call: &ScriptGunShopCall) -> Result<GunShopStatus, RuntimeError> {
        match call {
            ScriptGunShopCall::Open { ticket, player } => {
                assert_eq!(Some(*player), self.player);
                self.opened.push(ticket.clone());
                Ok(GunShopStatus::Open)
            }
            ScriptGunShopCall::Resume(ticket) if self.returned.as_ref() == Some(ticket) => {
                Ok(GunShopStatus::Returned)
            }
            ScriptGunShopCall::Resume(_) => Ok(GunShopStatus::Open),
        }
    }

    fn effect(
        &mut self,
        _: RuntimeView<'_>,
        _: RuntimeEffect,
        _: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        Err("unexpected effect in synthetic gun shop".into())
    }
}

#[test]
fn gun_shop_same_pc_reentry_cannot_consume_a_previous_return() {
    let mut memory = Memory::default();
    let mut p = program(b"gunshop_menu", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let mut host = MenuHost::default();
    let player = ActorReferenceId::from_existing(1);
    let mut budget = DispatchBudget::new(10).unwrap();
    for i in 0..2 {
        host.player = Some(player);
        p.call_owned_subroutine(&mut budget, &mut host).unwrap();
        let ticket = p.script_menu_ticket().unwrap().clone();
        assert_eq!(ticket, host.opened[i]);
        assert_eq!(ticket.pc(), 0);
        assert!(p.call_owned_subroutine(&mut budget, &mut host).is_err());
        // A missing player while the menu is active cannot skip the return.
        host.player = None;
        p.call_owned_process(30, &mut budget, &mut host).unwrap();
        let fields = &p.runtime().unwrap().fields;
        assert_eq!(
            (
                fields.program_counter(),
                fields.elapsed,
                fields.command_time
            ),
            (0, 1, 1)
        );
        assert_eq!(host.opened.len(), i + 1);
        host.returned = Some(ticket);
        p.call_owned_process(16, &mut budget, &mut host).unwrap();
        assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
        assert!(p.script_menu_ticket().is_none());
    }
    assert_ne!(host.opened[0], host.opened[1]);
    p.discard_runtime_host().unwrap();
}

#[test]
fn gun_shop_redirected_to_another_shop_opcode_refuses_the_original_ticket() {
    let mut memory = Memory::default();
    let mut p = program(b"gunshop_menu\ngunshop_menu", &mut memory);
    p.init_fresh_runtime(&mut memory).unwrap();
    let mut host = MenuHost {
        player: Some(ActorReferenceId::from_existing(1)),
        ..Default::default()
    };
    let mut budget = DispatchBudget::new(3).unwrap();
    p.call_owned_process(11, &mut budget, &mut host).unwrap();
    host.returned = p.script_menu_ticket().cloned();
    p.runtime.as_mut().unwrap().fields.scheduler.program_counter = 1;
    let error = p
        .call_owned_process(12, &mut budget, &mut host)
        .unwrap_err();
    assert!(format!("{error:?}").contains("script menu caller changed"));
    assert_eq!(host.opened.len(), 1);
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.command_time, 11);
    p.discard_runtime_host().unwrap();
}
