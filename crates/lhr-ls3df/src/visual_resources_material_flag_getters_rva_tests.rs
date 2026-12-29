use super::*;

#[test]
fn material_is_ckey_rva_0x2cd80_masks_full_word() {
    let mut resources = VisualResources::new().unwrap();
    let key = resources.create_material().unwrap();
    assert_eq!(resources.material_is_ckey(key).unwrap(), 0);
    resources.material_mut(key).unwrap().flags |= 0x2000_0000;
    assert_eq!(resources.material_is_ckey(key).unwrap(), 0x2000_0000);
    resources.material_mut(key).unwrap().flags &= !0x2000_0000;
    assert_eq!(resources.material_is_ckey(key).unwrap(), 0);
}

#[test]
fn material_is_animated_rva_0x2cd90_masks_full_word() {
    let mut resources = VisualResources::new().unwrap();
    let key = resources.create_material().unwrap();
    assert_eq!(resources.material_is_animated(key).unwrap(), 0);
    resources.material_mut(key).unwrap().flags |= 0x0400_0000;
    assert_eq!(resources.material_is_animated(key).unwrap(), 0x0400_0000);
}

#[test]
fn material_alpha_working_name_returns_stored_word() {
    let mut resources = VisualResources::new().unwrap();
    let key = resources.create_material().unwrap();
    assert_eq!(
        resources.material_alpha_value(key).unwrap().to_bits(),
        1f32.to_bits()
    );
    resources.material_mut(key).unwrap().alpha = 0.25;
    assert_eq!(
        resources.material_alpha_value(key).unwrap().to_bits(),
        0.25f32.to_bits()
    );
}
