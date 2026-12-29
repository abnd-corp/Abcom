cask "abcom" do
  version "1.0.0-beta.4"
  sha256 "9890dfd2db3a078c14528d99fc4996162b68db9c948bd06eed9ae0a5db8c7432"

  url "https://github.com/abnd-corp/Abcom/releases/download/v1.0.0-beta.4/abcom-macos-universal.tar.gz"
  name "Abcom"
  desc "Encrypted peer-to-peer LAN messenger"
  homepage "https://github.com/abnd-corp/Abcom"

  # L'application se met à jour elle-même : `brew upgrade` ne la remplace pas en concurrence.
  auto_updates true

  app "Abcom.app"

  uninstall launchctl: "Abcom",
            quit: "corp.abnd.abcom",
            delete: "~/Library/LaunchAgents/Abcom.plist"
end
