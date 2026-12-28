class NetworkInfo extends GSInfo {
    function GetAuthor() { return "TRIWIZARD"; }
    function GetName() { return "Network"; }
    function GetDescription() { return "Build benchmark routes"; }
    function GetVersion() { return 1; }
    function GetDate() { return "2026-12-28"; }
    function CreateInstance() { return "Network"; }
    function GetShortName() { return "TWIZ"; }
    function GetAPIVersion() { return "16"; }
}
RegisterGS(NetworkInfo());
