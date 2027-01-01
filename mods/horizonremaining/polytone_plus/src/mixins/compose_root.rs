fn compose_root_compat(
    base_source: horizon_assets::resource_source::ResourceSource,
    enabled: &[Pack],
    operation: impl FnOnce(horizon_assets::resource_source::ResourceSource, &[Pack]) -> ::std::io::Result<(horizon_assets::resource_source::ResourceSource, bool)>,
) -> ::std::io::Result<(horizon_assets::resource_source::ResourceSource, bool)> {
    let (source, overrides_leaves) = match operation(base_source, enabled) {
        ::core::result::Result::Ok(pair) => pair,
        ::core::result::Result::Err(err) => return ::core::result::Result::Err(err),
    };
    let files = source.list("assets/");
    let overlay = polytone_plus::augment_resource_pack(&files, |path| source.read(path).ok());
    if overlay.is_empty() {
        return ::core::result::Result::Ok((source, overrides_leaves));
    }
    let mut layered = ::std::collections::BTreeMap::new();
    for (path, bytes) in overlay {
        layered.insert(
            path,
            horizon_assets::resource_source::Resource::bytes(bytes),
        );
    }
    // Merge our virtual overlay on top of EVERY existing file in `source` using
    // Horizon's own `with_runtime_textures`, which retains all vanilla/pack files,
    // `underlay`, `shadowed`, `unmerged`, and `blocks_underlay`.
    let new_source = horizon_assets::resource_source::ResourceRoot::new(
        ::std::path::PathBuf::new(),
        ::std::path::PathBuf::new(),
        source,
    )
    .with_runtime_textures(layered, ::std::vec::Vec::new())
    .source()
    .clone();
    ::core::result::Result::Ok((new_source, overrides_leaves))
}
