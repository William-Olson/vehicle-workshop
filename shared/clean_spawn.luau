-- VISE 1.0.2.1. Ambient trunk contents are generated after creation, even
-- on cars with no cargo options in the donor's configuration.
if not vise.spawn or not vise.spawn.available() or not vise.events then return end
local models = {
    -- WORKSHOP_MODELS
}
local call = vise.native.call
local pending = {}

local function valid(h)
    return vise.native.handle_valid(h) and call("ENTITY::DOES_ENTITY_EXIST","h->b",h)
end

local function nearby(x,y,z,kind,visit)
    local set = call("ITEMSETS::CREATE_ITEMSET","b->i32",true)
    local n = call("ENTITY::_GET_ENTITIES_NEAR_POINT","v3,f32,i32,i32->i32",x,y,z,4,set,kind)
    for i=0,n-1 do
        local item = call("ITEMSETS::GET_INDEXED_ITEM_IN_ITEMSET","i32,i32->i32",i,set)
        visit(item)
    end
    call("ITEMSETS::DESTROY_ITEMSET","i32->",set)
end

-- Each of the two stock junk arrangements observed on 1.0.2.1 has
-- three recurring objects and optional extras. Require a complete
-- arrangement attached to this exact vehicle before clearing cargo.
local function hasJunk(car)
    local x,y,z = call("ENTITY::GET_ENTITY_COORDS","h,b->v3",car,true)
    local seen = {}
    nearby(x,y,z,3,function(item)
        local obj = call("MISC::_GET_OBJECT_FROM_INDEXED_ITEM","i32->h",item)
        if valid(obj) and call("ENTITY::IS_ENTITY_ATTACHED_TO_ENTITY","h,h->b",obj,car) then
            seen[call("ENTITY::GET_ENTITY_MODEL","h->u64",obj)] = true
        end
    end)
    return (seen["0xAF1C624C4834319E"] and seen["0xF5C7BE9DAE2E47C6"] and seen["0x52470789E119F465"])
        or (seen["0x8C1460D37D550A37"] and seen["0xCB95C6C2AA101CCB"] and seen["0x88B9382C3B9E47BE"])
end

-- VISE only enables the menu's game-side spawn events with an active
-- filter. Observe the final decision, never block or replace a spawn.
if not vise.spawn.on_vehicle(function() return nil end) then return end
vise.events.on("vise:vehicle_spawn",function(e)
    if e.action == "allow" and models[e.model] and #pending < 16 then
        table.insert(pending,{model=e.model,x=e.x,y=e.y,z=e.z,age=0})
    end
end)

local function finished(p)
    if p.age > 3 then return true end
    if p.car then
        if p.age < p.ready then return false end
        if not valid(p.car) or call("ENTITY::GET_ENTITY_MODEL","h->u64",p.car)~=p.model then return true end
        -- The trunk objects can stream in later than the vehicle.
        if not hasJunk(p.car) then
            p.ready = p.age + 0.2
            return false
        end
        call("VEHICLE::_CLEAR_CARGO_FROM_VEHICLE","h,b->",p.car,true)
        return true
    end

    -- Establish that this model wasn't here already. Reject ambiguous
    -- matches, then retain the full entity reference through streaming.
    if p.age > 1 then return true end
    local found, ambiguous
    nearby(p.x,p.y,p.z,2,function(item)
        local car = call("MISC::_GET_VEHICLE_FROM_INDEXED_ITEM","i32->h",item)
        if valid(car) and call("ENTITY::GET_ENTITY_MODEL","h->u64",car)==p.model then
            if found then ambiguous = true end
            found = car
        end
    end)
    if found then
        if ambiguous or p.age == 0 then return true end
        local x,y,z = call("ENTITY::GET_ENTITY_COORDS","h,b->v3",found,true)
        if (x-p.x)^2 + (y-p.y)^2 > 0.25 or math.abs(z-p.z)>1.5 then return true end
        p.car, p.ready = found, p.age + 0.75
    end
    return false
end

vise.on_tick(function(dt)
    if #pending == 0 then return end
    if not vise.native.available() then table.clear(pending) return end
    for i=#pending,1,-1 do
        local p = pending[i]
        if finished(p) then table.remove(pending,i) else p.age += dt end
    end
end)
