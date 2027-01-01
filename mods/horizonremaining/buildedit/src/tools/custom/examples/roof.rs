r#"-- A roof over a box: the walls below it are left alone.
tool {
    name = "Roof",
    about = "Puts a roof over a building. Click two opposite corners of the walls it should stand on.",
    icon = { light = "M5 13V21H19V13", amber = "M2 12.500L12 4L22 12.500Z" },
    kind = "box",
    group = "Build",
    options = {
        { id = "style", name = "Style", type = "choice", choices = { "Gable", "Hip" },
            about = "Gable has two slopes and closed ends, Hip slopes on all four sides." },
        { id = "stairs", name = "Stairs", type = "block", default = "spruce_stairs",
            about = "The stairs the slopes are made of; they turn the right way by themselves." },
        { id = "full", name = "Ridge and ends", type = "block", default = "spruce_planks",
            about = "Whole blocks for the ridge and the closed ends." },
        { id = "over", name = "Overhang", type = "number", min = 0, max = 4, default = 1,
            about = "How far the roof reaches beyond the walls." },
    },
}

-- Stairs that rise towards `way`.
local function step(x, y, z, way, shape)
    setBlock(x, y, z, withBlockProperty(options.stairs, "facing=" .. way, "shape=" .. (shape or "straight")))
end

local function gable(x1, z1, x2, z2, y)
    -- The ridge follows the longer side.
    local long = x2 - x1 >= z2 - z1
    local from, to = long and z1 or x1, long and z2 or x2
    local first, last = long and x1 or z1, long and x2 or z2
    local function put(along, across, height, way)
        local x, z = long and along or across, long and across or along
        if way then step(x, height, z, way) else setBlock(x, height, z, options.full) end
    end
    while from <= to do
        for i = first, last do
            if from == to then
                put(i, from, y)
            else
                put(i, from, y, long and "south" or "east")
                put(i, to, y, long and "north" or "west")
            end
        end
        -- The two ends are closed where the walls stand, not in the overhang.
        for across = from + 1, to - 1 do
            put(first + options.over, across, y)
            put(last - options.over, across, y)
        end
        from, to, y = from + 1, to - 1, y + 1
    end
end

local function hip(x1, z1, x2, z2, y)
    while x1 <= x2 and z1 <= z2 do
        if x1 == x2 or z1 == z2 then
            fillBox(x1, y, z1, x2, y, z2, options.full)
            return
        end
        for x = x1 + 1, x2 - 1 do step(x, y, z1, "south") step(x, y, z2, "north") end
        for z = z1 + 1, z2 - 1 do step(x1, y, z, "east") step(x2, y, z, "west") end
        step(x1, y, z1, "south", "outer_left")
        step(x2, y, z1, "south", "outer_right")
        step(x1, y, z2, "north", "outer_right")
        step(x2, y, z2, "north", "outer_left")
        x1, z1, x2, z2, y = x1 + 1, z1 + 1, x2 - 1, z2 - 1, y + 1
    end
end

function run(box)
    local o = options.over
    local build = options.style == "Hip" and hip or gable
    build(box.min.x - o, box.min.z - o, box.max.x + o, box.max.z + o, box.max.y + 1)
end
"#
