r#"-- Makes a wall look old: worn patches, damp from below, blocks missing along the edges.
tool {
    name = "Weather Wall",
    about = "Makes the selected walls look old: worn patches, damp stones below, holes at open edges.",
    icon = { light = "M3 4H21V20H3ZM3 9.500H21M3 14.700H21M9 4V9.500M9 14.700V20", amber = "M15.5 4L12.5 9L16.5 13L13 20" },
    kind = "operation",
    options = {
        { id = "wear", name = "Wear", type = "number", min = 0.0, max = 1.0, default = 0.35,
            about = "How much of the wall is worn." },
        { id = "worn", name = "Worn blocks", type = "blocks", default = { { "cracked_stone_bricks", 2 }, "cobblestone", "andesite" },
            about = "What worn places turn into, drawn by its share." },
        { id = "damp", name = "Damp height", type = "number", min = 0, max = 32, default = 4,
            about = "How many blocks from the lower edge are damp. It fades out upwards." },
        { id = "mossy", name = "Damp blocks", type = "blocks", default = { "mossy_stone_bricks", "mossy_cobblestone" },
            about = "What damp places turn into, drawn by its share." },
        { id = "crumble", name = "Crumble", type = "number", min = 0.0, max = 1.0, default = 0.15,
            about = "How often a block falls out where the wall is open on many sides." },
    },
}

function run(box)
    for y = box.min.y, box.max.y do
        for z = box.min.z, box.max.z do
            for x = box.min.x, box.max.x do
                if isSelected(x, y, z) and isFullBlock(getBlock(x, y, z)) then
                    -- 0 to 1 in soft patches.
                    local patch = fractalNoise(x / 6, y / 6, z / 6) * 0.5 + 0.5
                    local damp = 1 - (y - box.min.y) / math.max(1, options.damp)
                    if exposure(x, y, z) > 0.6 and chance(options.crumble) then
                        setBlock(x, y, z, blocks.air)
                    elseif damp > 0 and chance(damp * (patch + 0.3)) then
                        setBlock(x, y, z, options.mossy)
                    elseif patch < options.wear and chance(0.8) then
                        setBlock(x, y, z, options.worn)
                    end
                end
            end
        end
    end
end
"#
