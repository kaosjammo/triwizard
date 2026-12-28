class DispatchInfo extends AIInfo {
    function GetAuthor() { return "TRIWIZARD"; }
    function GetName() { return "Dispatch"; }
    function GetDescription() { return "Keep the transport company active"; }
    function GetVersion() { return 1; }
    function GetDate() { return "2026-12-28"; }
    function CreateInstance() { return "Dispatch"; }
    function GetShortName() { return "TWID"; }
    function GetAPIVersion() { return "16"; }
}
RegisterAI(DispatchInfo());
