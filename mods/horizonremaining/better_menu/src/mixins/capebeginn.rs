fn beginn(m: &Mob, out: &mut Vec<horizon_client_render::render_geometry::Vertex>) {
    ::mod_better_menu::cape::netz::beginnt(out.len(), (m.id, ::core::ptr::from_ref(out) as usize));
}
