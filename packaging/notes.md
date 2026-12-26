
### Quel fichier prendre

| Système | Fichier |
|---|---|
| **Windows 10/11**, cas le plus courant | `RMoney-@V@-windows-x64-setup.exe` |
| Windows 32 bits | `RMoney-@V@-windows-x86-setup.exe` |
| Windows sur puce ARM (Snapdragon) | `RMoney-@V@-windows-arm64-setup.exe` |
| **Mac Apple Silicon** (M1 et suivants) | `RMoney-@V@-macos-silicon.dmg` |
| Mac Intel | `RMoney-@V@-macos-intel.dmg` |
| **Linux** x64 | `RMoney-@V@-linux-x64-setup.run` |
| Linux ARM 64 bits | `RMoney-@V@-linux-arm64-setup.run` |

**Windows** : lancer l'installateur. Il n'a pas de certificat payant : si SmartScreen s'affiche, choisir « Informations complémentaires » puis « Exécuter quand même ».

**macOS 14.5 ou plus récent** : ouvrir l'image et glisser RMoney dans Applications. L'application n'est pas validée par Apple : au premier lancement, passer par Réglages Système, Confidentialité et sécurité, puis « Ouvrir quand même ».

**Linux** : `sh RMoney-@V@-linux-x64-setup.run`, puis suivre l'assistant. WebKitGTK 4.1 est nécessaire.

Pour vérifier qu'un fichier vient bien de ce dépôt : `gh attestation verify FICHIER --repo WinstoneDev/RMoney`.
