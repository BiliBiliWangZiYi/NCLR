r#"-- Slabs that wind round a pillar, half a block at a time.
tool {
    name = "Spiral Stairs",
    about = "Builds stairs of slabs that wind round a pillar. Click the ground where the pillar should stand.",
    icon = { light = "M12 2V22", amber = "M12 20H20M12 16H17M12 12H4M12 8H7M12 4H20" },
    kind = "points",
    points = 1,
    group = "Build",
    options = {
        { id = "height", name = "Height", type = "number", min = 2, max = 128, default = 16,
            about = "How high the stairs lead, in blocks." },
        { id = "radius", name = "Radius", type = "number", min = 1, max = 16, default = 4,
            about = "How far the steps reach from the pillar." },
        { id = "turn", name = "Height of a turn", type = "number", min = 3, max = 24, default = 6,
            about = "How many blocks one goes up in a full turn. Less than 3 leaves no room for the head." },
        { id = "left", name = "Turn left", type = "switch", default = false,
            about = "Off: they wind to the right on the way up." },
        { id = "step", name = "Steps", type = "block", default = "stone_brick_slab",
            about = "The slab the steps are made of." },
        { id = "pillar", name = "Pillar", type = "block", default = "polished_andesite",
            about = "The block in the middle." },
    },
}

function run(points)
    local foot = points[1]:add(vec(0, 1, 0))
    local r = options.radius
    for dx = -r, r do
        for dz = -r, r do
            local far = math.sqrt(dx * dx + dz * dz)
            if far > 0 and far < r + 0.5 then
                -- Where in the turn this column stands, 0 to 1.
                local part = math.atan2(dz, options.left and -dx or dx) / (2 * math.pi) % 1
                local half = math.floor(part * options.turn * 2)
                while half < options.height * 2 do
                    local kind = half % 2 == 0 and "bottom" or "top"
                    setBlock(foot.x + dx, foot.y + half // 2, foot.z + dz, withBlockProperty(options.step, "type=" .. kind))
                    half = half + options.turn * 2
                end
            end
        end
    end
    fillLine(foot, foot:add(vec(0, options.height - 1, 0)), 0, options.pillar)
end
"#
