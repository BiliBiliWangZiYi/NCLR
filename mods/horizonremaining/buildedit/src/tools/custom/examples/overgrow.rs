r#"-- Moss and plants on top of blocks, vines down their sides. Sheltered places grow over first.
tool {
    name = "Overgrow",
    about = "Lets moss, plants and vines grow over walls and roofs. Paint over a building to make it look abandoned.",
    icon = { light = "M4 20V5H20V20ZM4 12.500H20M12 5V12.5", amber = "M7 5V10M15 5V15M7 9L9 11.500L7 14L5 11.500ZM15 13L17.5 16L15 19L12.5 16Z" },
    kind = "brush",
    group = "Nature",
    options = {
        { id = "amount", name = "Amount", type = "number", min = 0.0, max = 1.0, default = 0.5,
            about = "How much grows in one stroke. Go over it again for more." },
        { id = "shade", name = "Prefer shade", type = "switch", default = true,
            about = "Corners and places under overhangs grow over first, as they stay damp." },
        { id = "vines", name = "Longest vine", type = "number", min = 0, max = 12, default = 4,
            about = "How many blocks a vine hangs down at most. 0 leaves vines out." },
        { id = "ground", name = "Ground", type = "block", default = "moss_block",
            about = "What the tops of solid blocks turn into, in patches." },
        { id = "plants", name = "Plants", type = "blocks", default = { { "moss_carpet", 4 }, { "short_grass", 2 }, "fern" },
            about = "What grows on top of blocks, drawn by its share." },
    },
}

local function vine(x, y, z, side)
    local state = withBlockProperty(blocks.vine, side .. "=true")
    for i = 0, math.random(0, options.vines) - 1 do
        if not isAir(getBlock(x, y - i, z)) then return end
        setBlock(x, y - i, z, state)
    end
end

function paint(x, y, z)
    local likely = options.amount
    if options.shade then likely = likely * (1.6 - exposure(x, y, z)) end

    local here = getBlock(x, y, z)
    if isFullBlock(here) then
        -- Patches, not single blocks: noise instead of chance.
        if isReplaceable(getBlock(x, y + 1, z)) and fractalNoise(x / 9, y / 9, z / 9) < likely * 2 - 1 then
            return options.ground
        end
    elseif isAir(here) and chance(likely) then
        if isFullBlock(getBlock(x, y - 1, z)) then return pick(options.plants) end
        for _, side in ipairs({ "north", "east", "south", "west" }) do
            if isFullBlock(getBlock(vec(x, y, z):add(facingVec(side)))) then return vine(x, y, z, side) end
        end
    end
end
"#
