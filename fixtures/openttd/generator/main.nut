class Network extends GSController {}
function Network::Start() {
    GSLog.Info("Starting");
    this.Sleep(150);
    GSCompany.ChangeBankBalance(0, 5000000, GSCompany.EXPENSES_OTHER, GSMap.TILE_INVALID);
    local mode = GSCompanyMode(0);
    local ports = [];
    foreach (town, _ in GSTownList()) {
        local centre = GSTown.GetLocation(town);
        local built = false;
        GSLog.Info("Town " + town);
        for (local d = 3; d < 14 && !built; d++) {
            for (local i = -d; i <= d && !built; i++) {
                foreach (off in [[i,d],[i,-d],[d,i],[-d,i]]) {
                    local tile = centre + off[0] + off[1] * GSMap.GetMapSizeX();
                    if (!GSMap.IsValidTile(tile)) continue;
                    if (GSAirport.BuildAirport(tile, GSAirport.AT_LARGE, GSStation.STATION_NEW)) {
                        ports.append(tile);
                        GSLog.Info("Airport " + tile);
                        built = true;
                        break;
                    }
                }
            }
        }
        GSLog.Info(GSError.GetLastErrorString());
        if (ports.len() >= 10) break;
    }
    foreach (engine, _ in GSEngineList(GSVehicle.VT_AIR)) {
        if (!GSEngine.IsBuildable(engine)) continue;
        for (local i = 0; i < ports.len() * 2; i++) {
            local a = ports[i % ports.len()];
            local b = ports[(i+1) % ports.len()];
            local v = GSVehicle.BuildVehicle(GSAirport.GetHangarOfAirport(a), engine);
            if (!GSVehicle.IsValidVehicle(v)) { GSLog.Info(GSError.GetLastErrorString()); break; }
            if (GSOrder.AppendOrder(v, a, GSOrder.OF_NONE) && GSOrder.AppendOrder(v, b, GSOrder.OF_NONE)
                && GSVehicle.StartStopVehicle(v)) GSLog.Info("Started " + v);
            else GSLog.Info(GSError.GetLastErrorString());
        }
        break;
    }
    GSRoad.SetCurrentRoadType(GSRoad.ROADTYPE_ROAD);
    local bus = null;
    foreach (e, _ in GSEngineList(GSVehicle.VT_ROAD)) {
        if (GSEngine.IsBuildable(e) && GSEngine.GetCargoType(e) == 0) { bus = e; break; }
    }
    foreach (town, _ in GSTownList()) {
        local centre = GSTown.GetLocation(town);
        local built = false;
        for (local d = 2; d < 11 && !built; d++) {
            foreach (axis in [1, GSMap.GetMapSizeX()]) {
                local side = axis == 1 ? GSMap.GetMapSizeX() : 1;
                foreach (sign in [-1, 1]) {
                    local mid = centre + sign * d * side;
                    local a = mid - 4 * axis;
                    local b = mid + 4 * axis;
                    local depot = mid + side;
                    if (!GSMap.IsValidTile(a) || !GSMap.IsValidTile(b)) continue;
                    {
                        local test = GSTestMode();
                        if (!GSRoad.BuildRoad(a + axis, b - axis) ||
                            !GSRoad.BuildRoadDepot(depot, mid) ||
                            !GSRoad.BuildRoadStation(a, a + axis, GSRoad.ROADVEHTYPE_BUS, GSStation.STATION_NEW) ||
                            !GSRoad.BuildRoadStation(b, b - axis, GSRoad.ROADVEHTYPE_BUS, GSStation.STATION_NEW)) continue;
                    }
                    if (!GSRoad.BuildRoad(a + axis, b - axis) || !GSRoad.BuildRoadDepot(depot, mid) ||
                        !GSRoad.BuildRoadStation(a, a + axis, GSRoad.ROADVEHTYPE_BUS, GSStation.STATION_NEW) ||
                        !GSRoad.BuildRoadStation(b, b - axis, GSRoad.ROADVEHTYPE_BUS, GSStation.STATION_NEW)) continue;
                    GSRoad.BuildRoad(mid, depot);
                    GSRoad.BuildRoad(a + axis, a);
                    GSRoad.BuildRoad(b - axis, b);
                    for (local j = 0; j < 3; j++) {
                        local v = GSVehicle.BuildVehicle(depot, bus);
                        if (GSOrder.AppendOrder(v,a,GSOrder.OF_NONE) && GSOrder.AppendOrder(v,b,GSOrder.OF_NONE)
                            && GSVehicle.StartStopVehicle(v)) GSLog.Info("Bus " + v);
                        else GSLog.Info(GSError.GetLastErrorString());
                    }
                    built = true;
                    break;
                }
                if (built) break;
            }
        }
    }
    while (true) this.Sleep(1000);
}
