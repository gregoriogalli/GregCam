# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

Gli installer Windows di GregCamSettings sono firmati con un certificato rilasciato a SignPath Foundation. Vengono firmati solo i file compilati da questo repository dalla CI di GitHub Actions (`.github/workflows/build.yml`), e ogni firma viene approvata a mano.

## Ruoli del team

| Ruolo | Chi |
|---|---|
| Autori (committer) | [Gregorio Galli](https://github.com/gregoriogalli) |
| Revisori | [Gregorio Galli](https://github.com/gregoriogalli) |
| Approvatori delle firme | [Gregorio Galli](https://github.com/gregoriogalli) |

Le modifiche di chi non è committer vengono riviste prima del merge. Tutti i membri usano l'autenticazione a più fattori su GitHub e su SignPath.

## Privacy

GregCamSettings non raccoglie e non invia dati personali o di utilizzo. L'unico collegamento di rete è il controllo degli aggiornamenti: all'avvio (si può disattivare in Preferenze) l'app scarica il file pubblico `latest.json` dalle release di GitHub di questo repository, e scarica l'installer solo se l'utente sceglie di aggiornare. Come per ogni download da GitHub, si applica l'[informativa sulla privacy di GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).

I profili e le impostazioni restano sul computer, nella cartella di configurazione dell'utente.

## Disinstallazione

GregCamSettings si disinstalla dalle impostazioni del sistema (Windows: App installate). L'avvio automatico, se attivato, si toglie da Preferenze o con la disinstallazione.
