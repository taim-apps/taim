{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.taim;
in
{
  options.programs.taim = {
    enable = lib.mkEnableOption "Taim";
    package = lib.mkPackageOption pkgs "taim" { };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
  };
}
