r#"-- A stone bridge between two points: a rising deck over an arch.
tool {
    name = "Arch Bridge",
    about = "Builds a stone bridge with an arch between two points. Click both ends, move them until it fits, then place it.",
    icon = { light = "M2 21V14H5V21M22 21V14H19V21", amber = "M2 10C8 5 16 5 22 10M7 21C7 12 17 12 17 21" },
    kind = "points",
    points = 2,
    group = "Build",
    options = {
        { id = "width", name = "Width", type = "number", min = 1, max = 15, default = 5,
            about = "How wide the way over the bridge is, in blocks." },
        { id = "rise", name = "Rise", type = "number", min = 0, max = 20, default = 3,
            about = "How much higher the middle is than the ends." },
        { id = "foot", name = "Foot", type = "number", min = 1, max = 30, default = 5,
            about = "How far the arch reaches down at the ends." },
        { id = "stone", name = "Stone", type = "blocks", default = { { "stone_bricks", 5 }, "cracked_stone_bricks", "mossy_stone_bricks" },
            about = "What the arch is built of, drawn by its share." },
        { id = "deck", name = "Deck", type = "block", default = "polished_andesite",
            about = "What one walks on." },
        { id = "rail", name = "Railing", type = "block", default = "stone_brick_wall",
            about = "What stands on both sides." },
        { id = "rails", name = "With railing", type = "switch", default = true,
            about = "Turn off for a bridge without sides." },
    },
}

function run(points)
    local a, b = points[1], points[2]
    local along = vec(b.x - a.x, 0, b.z - a.z)
    local side = vec(-along.z, 0, along.x):unit()
    local half = (options.width - 1) / 2
    -- Half steps, so that no hole stays in a bridge that runs askew.
    local steps = math.max(1, math.ceil(along:length() * 2))

    for i = 0, steps do
        local t = i / steps
        local middle = a:lerp(b, t)
        local top = math.floor(middle.y + options.rise * math.sin(math.pi * t) + 0.5)
        -- Half an ellipse, from the foot up to just below the deck.
        local arch = math.sqrt(math.max(0, 1 - (2 * t - 1) ^ 2))
        local under = math.floor(middle.y - options.foot + (options.rise + options.foot - 1) * arch + 0.5)

        for w = -half, half, 0.5 do
            local p = middle:add(side:mul(w)):round()
            for y = math.min(under, top - 1), top - 1 do setBlock(p.x, y, p.z, options.stone) end
            setBlock(p.x, top, p.z, options.deck)
        end
        if options.rails then
            for _, w in ipairs({ -half, half }) do
                local p = middle:add(side:mul(w)):round()
                setBlock(p.x, top + 1, p.z, options.rail)
            end
        end
    end
end
"#
