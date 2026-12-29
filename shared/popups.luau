-- Vehicle Workshop, RAGE 1.0.2.1. Only converted models enter this table.
local call = vise.native.call
local models = {
    -- WORKSHOP_MODELS
}
local rearLeft = 1
local low, high = 0xC6A2C4F2, 0xE3A0BAC9
local tracked, target, door
local delay, pending, stroke = 0, 0, 0

local function actuator(car)
    local mode = models[call("ENTITY::GET_ENTITY_MODEL","h->u64",car)]
    if mode == true and call("VEHICLE::_DOES_VEHICLE_HAVE_DOOR","h,i32->b",car,rearLeft) then return true end
    if mode == false and call("VEHICLE::IS_VEHICLE_A_CONVERTIBLE","h,b->b",car,false) then return false end
    return nil
end

local function driverCar()
    local ped = call("PLAYER::GET_PLAYER_PED","i32->h",0)
    if not vise.native.handle_valid(ped) or not call("PED::IS_PED_IN_ANY_VEHICLE","h,b->b",ped,false) then return end
    local car = call("PED::GET_VEHICLE_PED_IS_USING","h,b->h",ped,false)
    if vise.native.handle_valid(car) and call("VEHICLE::GET_PED_IN_VEHICLE_SEAT","h,i32->h",car,-1) == ped then
        local mode = actuator(car)
        if mode ~= nil then return car, mode end
    end
end

vise.on_tick(function(dt)
    delay -= dt
    if delay > 0 then return end
    delay = 0.08
    if not vise.native.available() or not call("PLAYER::_IS_PLAYER_SPAWNED","->b") then
        tracked, door = nil, nil
        return
    end
    local car, mode = driverCar()
    if car ~= tracked or mode ~= door then
        if tracked and call("ENTITY::DOES_ENTITY_EXIST","h->b",tracked) and actuator(tracked) == door then
            if door then
                call("VEHICLE::SET_VEHICLE_DOOR_SHUT","h,i32,b->",tracked,rearLeft,true)
            else
                call("VEHICLE::RAISE_CONVERTIBLE_ROOF","h,b->",tracked,true)
            end
        end
        tracked, door, target, pending = car, mode, nil, 0
    end
    if not car then return end
    local on = call("VEHICLE::_GET_LIGHTS_STATE","h,u32->b",car,low)
        or call("VEHICLE::_GET_LIGHTS_STATE","h,u32->b",car,high)
    if door then
        if target ~= on then
            target, stroke = on, 0
            if on then
                call("VEHICLE::SET_VEHICLE_DOOR_OPEN","h,i32,b,b->",car,rearLeft,false,false)
            else
                call("VEHICLE::SET_VEHICLE_DOOR_SHUT","h,i32,b->",car,rearLeft,false)
            end
        end
        if on then
            -- A free door settles partway open. Drive the hinge, then hold
            -- its full travel each frame so the beam stays level.
            delay = 0
            stroke += math.min(dt, 0.05)
            if stroke < 0.5 then
                local t = math.min(1, stroke / 0.42)
                call("VEHICLE::SET_VEHICLE_DOOR_CONTROL","h,i32,i32,f32->",car,rearLeft,5,t*t*(3-2*t))
            else
                call("VEHICLE::SET_VEHICLE_DOOR_OPEN","h,i32,b,b->",car,rearLeft,false,true)
            end
        end
        return
    end
    local state = call("VEHICLE::GET_CONVERTIBLE_ROOF_STATE","h->i32",car)
    if state == (if on then 2 else 0) then
        target, pending = nil, 0
        return
    end
    pending += 1
    local force = pending >= 20
    if force or (target ~= on and state ~= 1 and state ~= 3) then
        call(on and "VEHICLE::LOWER_CONVERTIBLE_ROOF" or "VEHICLE::RAISE_CONVERTIBLE_ROOF","h,b->",car,force)
        target, pending = on, 0
    end
end)
