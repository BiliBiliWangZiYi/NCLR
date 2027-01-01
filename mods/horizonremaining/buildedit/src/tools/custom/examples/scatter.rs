r#"-- Different things on flat and on steep ground.
tool {
    name = "Scatter by Slope",
    about = "Puts plants where the ground is flat and stones where it is steep. Good for giving hills and paths life.",
    icon = { light = "M2 20L9 11H22", amber = "M13 11V7M19 11V7M13 2.500L15 5L13 7.500L11 5ZM19 2.500L21 5L19 7.500L17 5ZM2 14L4.5 11.500L6.5 13L5 16Z" },
    kind = "brush",
    group = "Nature",
    options = {
        { id = "amount", name = "Amount", type = "number", min = 0.0, max = 1.0, default = 0.25,
            about = "How many places get something." },
        { id = "slope", name = "Steep from", type = "number", min = 0, max = 90, default = 35,
            about = "From this angle on the ground counts as steep, in degrees." },
        { id = "flat", name = "On flat ground", type = "blocks", default = { { "short_grass", 6 }, "poppy", "dandelion", "azure_bluet" },
            about = "What stands on flat ground, drawn by its share." },
        { id = "steep", name = "On steep ground", type = "blocks", default = { "cobblestone_slab", "stone_button", "andesite_slab" },
            about = "What lies on steep ground, drawn by its share." },
        { id = "clumps", name = "In clumps", type = "switch", default = true,
            about = "In groups with free ground between them instead of evenly." },
    },
}

function paint(x, y, z)
    if not isAir(getBlock(x, y, z)) or not isFullBlock(getBlock(x, y - 1, z)) then return end

    local likely = options.amount
    if options.clumps then likely = likely * (1 + 2 * getSimplexNoise(x / 7, y / 7, z / 7)) end
    if not chance(likely) then return end

    if getSlope(x, y - 1, z) < options.slope then return pick(options.flat) end
    local block = pick(options.steep)
    -- Buttons lie on the ground; blocks without this property stay as they are.
    return withBlockProperty(block, "face=floor")
end
"#
