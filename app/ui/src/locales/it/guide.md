# Guida utente di MailStore

## Cosa fa MailStore

MailStore scarica una copia della tua posta e la conserva in una cartella scelta da te. Puoi mettere
la cartella su un'unità tua, e da lì leggere e cercare la posta.

MailStore si limita a leggere dal server di posta. Non invia email. Non modifica, non sposta e non
cancella mai nulla sul server, e non segna i messaggi come letti.

## Crea un archivio

L'archivio è la cartella che contiene la tua posta. Per iniziare, crea un archivio e scegli dove
mettere la cartella.

- Puoi usare un disco interno, un disco esterno o una chiavetta USB.
- Scegli una cartella che non contenga già un archivio. Una cartella usata solo per MailStore è la
  più facile da copiare per il backup.
- Non mettere l'archivio su una cartella di rete o in una cartella cloud come OneDrive o Dropbox. Lì
  MailStore non può proteggere l'archivio da due scritture contemporanee.
- Lascia abbastanza spazio libero. Gli allegati grandi ne occupano la maggior parte.

## Cifratura, password e codice di recupero

Quando crei un archivio scegli se cifrarlo o lasciarlo in chiaro. La cifratura è la scelta
predefinita.

### Archivio cifrato

I messaggi, l'indice di ricerca, le password degli account e i token di accesso sono cifrati. Per
aprirlo serve la password dell'archivio. Scegli una password lunga, che non usi altrove.

Chi ha in mano l'unità può comunque capire che contiene un archivio MailStore, e vedere più o meno
quanti messaggi ci sono e quanto sono grandi.

### Archivio in chiaro

Non viene cifrato nulla. Non c'è password. Chiunque abbia la cartella può leggere la tua posta, le
password degli account e i token di accesso, e potrebbe usarli per entrare nella tua casella. Se
perdi un'unità del genere, cambia le password e revoca l'accesso di MailStore presso il tuo
provider.

### Codice di recupero

Quando crei un archivio cifrato, MailStore mostra un codice di recupero: otto gruppi di quattro
caratteri. **Viene mostrato una sola volta.**

- Scrivilo o stampalo subito.
- Conservalo separatamente dall'unità. Chi ha sia l'unità sia il codice può aprire l'archivio.
- Se dimentichi la password, il codice apre l'archivio e ti permette di impostarne una nuova.
- Il codice resta lo stesso quando cambi la password.

**Se perdi sia la password sia il codice di recupero, la tua posta non si può recuperare.** Nessuno
può reimpostarli per te.

## Aggiungi un account

Per archiviare una casella, aggiungi il suo account. MailStore conosce già le impostazioni del
server di questi provider.

| Provider                   | Come si accede                             | Pagina di aiuto                                                                                                                   |
| -------------------------- | ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------- |
| Gmail                      | Dal browser, o con una password per le app | [Crea una password per le app](https://myaccount.google.com/apppasswords)                                                         |
| Outlook.com, Hotmail, Live | Dal browser                                | [Aiuto Microsoft](https://support.microsoft.com/en-us/outlook/pop-imap-and-smtp-settings-for-outlook-com)                         |
| Microsoft 365              | Dal browser                                | [Aiuto Microsoft](https://learn.microsoft.com/en-us/exchange/clients-and-mobile-in-exchange-online/pop3-and-imap4/pop3-and-imap4) |
| Yahoo Mail                 | Password per le app                        | [Sicurezza account Yahoo](https://login.yahoo.com/account/security)                                                               |
| iCloud Mail                | Password per le app                        | [Aiuto Apple](https://support.apple.com/en-us/102525)                                                                             |
| AOL Mail                   | Password per le app                        | [Aiuto AOL](https://help.aol.com/articles/Create-and-manage-app-password)                                                         |
| Fastmail                   | Password per le app                        | [Aiuto Fastmail](https://www.fastmail.help/hc/en-us/articles/1500000278342-Server-names-and-ports)                                |
| Zoho Mail                  | Password o password per le app             | [Aiuto Zoho](https://www.zoho.com/mail/help/imap-access.html)                                                                     |
| GMX                        | Password                                   | [Aiuto GMX](https://hilfe.gmx.net/pop-imap/imap/index.html)                                                                       |
| WEB.DE                     | Password                                   | [Aiuto WEB.DE](https://hilfe.web.de/pop-imap/imap/imap-serverdaten.html)                                                          |
| Libero                     | Password                                   | [Aiuto Libero](https://aiuto.libero.it/articolo/mail/configurare-libero-mail-con-client-di-posta-imap-e-smtp/)                    |
| Virgilio                   | Password                                   | [Aiuto Virgilio](https://aiuto.virgilio.it/articolo/mail/configurare-virgilio-mail-con-client-di-posta-imap-e-smtp/)              |
| Tiscali                    | Password                                   | [Aiuto Tiscali](https://assistenza.tiscali.it/)                                                                                   |
| Alice / TIM                | Password                                   | [Aiuto TIM](https://www.tim.it/assistenza/assistenza-tecnica/mail/configurazione/protocolli-posta)                                |
| Aruba                      | Password                                   | [Aiuto Aruba](https://guide.aruba.it/hosting-e-domini/email/configurazione-posta/parametri-configurazione-posta)                  |

Per qualsiasi altro server IMAP inserisci il nome del server, la porta (spesso 993), il tipo di
connessione (TLS o STARTTLS), il nome utente e la password. Il server deve avere un certificato di
sicurezza valido. Le connessioni non cifrate non sono possibili.

### Accesso dal browser

MailStore apre il tuo browser abituale. Accedi lì con lo stesso indirizzo dell'account e autorizza
l'accesso. Quella password non la scrivi in MailStore. A volte un provider chiude questa
autorizzazione e devi accedere di nuovo.

Se MailStore dice che l'accesso dal browser non è disponibile, per Gmail usa una password per le
app. Outlook.com e Microsoft 365 funzionano solo con l'accesso dal browser.

### Password per le app

È una password separata che il tuo provider crea per un singolo programma. La usi al posto della
password normale.

Per Gmail:

1. Attiva la
   [verifica in due passaggi](https://myaccount.google.com/signinoptions/two-step-verification).
2. Crea una [password per le app](https://myaccount.google.com/apppasswords).
3. Copiala subito, perché Google non la mostra più. Usala come password dell'account.

Per gli altri provider, crea la password per le app nelle impostazioni di sicurezza del tuo account.

## Scarica la posta

Per scaricare la posta, sincronizza l'account. MailStore scarica tutte le cartelle che il server
mette a disposizione, allegati compresi. La posta nuova entra nell'archivio solo quando sincronizzi
di nuovo.

- La prima sincronizzazione può richiedere molto tempo. Le successive scaricano solo le novità.
- Puoi annullare una sincronizzazione. La posta già scaricata resta, e la volta dopo si riprende.
- Se cade la connessione, sincronizza di nuovo.
- Se alcune cartelle o alcuni messaggi non riescono, MailStore li segnala e riprova alla
  sincronizzazione successiva.

La sincronizzazione aggiunge soltanto. Un messaggio che cancelli sul server resta nel tuo archivio.
Un messaggio che sposti in un'altra cartella sul server può poi comparire in entrambe.

Prima di cancellare posta sul server per liberare spazio, controlla che la sincronizzazione sia
finita senza errori e di avere un backup.

## Leggi la posta

Sfoglia gli account e le loro cartelle, e apri un messaggio per leggerlo. Puoi dare a una cartella
un nome diverso nell'archivio. Il nome sul server non cambia.

Le immagini che un messaggio scaricherebbe da internet sono bloccate. Così le immagini traccianti
non possono dire al mittente che l'hai aperto.

Puoi salvare un allegato o aprirlo con un altro programma.

- Un file che salvi è un file normale. La password dell'archivio non lo protegge.
- In un archivio cifrato, MailStore ti chiede conferma prima di aprire un allegato con un altro
  programma. Scrive sul computer una copia temporanea leggibile, e la cancella quando blocchi
  l'archivio o chiudi MailStore. Dopo un arresto anomalo la copia può rimanere lì. Può rimanere
  anche se un altro programma ha ancora il file aperto quando blocchi l'archivio o chiudi
  MailStore.

## Cerca

La ricerca esplora tutto l'archivio, in tutti gli account. Trova le parole:

- nell'oggetto
- nell'indirizzo email del mittente
- nel testo del messaggio
- nel testo degli allegati TXT, HTML, PDF e Word (DOCX)

Non cerca nel nome visualizzato del mittente, nei destinatari o nella data.

- Un messaggio deve contenere tutte le parole che scrivi.
- L'ultima parola può essere solo l'inizio: `fatt` trova `fattura`.
- Maiuscole e accenti non contano.
- `AND`, `OR`, `NOT` e le virgolette non sono comandi. La ricerca non può cercare una frase esatta.

Non tutto il testo degli allegati è ricercabile. Le immagini di pagine scansionate non contengono
testo da trovare. I file molto grandi, danneggiati o lenti da leggere possono restare esclusi, e
così alcuni file di un messaggio con molti allegati.

## Cancella dall'archivio

Puoi cancellare un singolo messaggio, svuotare una cartella, o eliminare una cartella con le sue
sottocartelle.

**Non si può annullare.** MailStore ricorda cosa hai cancellato e non lo scarica più, anche se è
ancora sul server. Il server non viene toccato.

- Cancellare un messaggio lo toglie da tutte le cartelle dell'archivio.
- Quando svuoti o elimini una cartella, un messaggio presente anche in un'altra cartella rimane.
- Una cartella eliminata che esiste ancora sul server ricompare alla sincronizzazione successiva. I
  messaggi che hai cancellato no.
- I backup precedenti contengono ancora la posta cancellata.
- La cancellazione non è una distruzione sicura dei dati. Il file di un messaggio tenuto aperto da
  un altro programma può restare sull'unità. In un archivio in chiaro si può ancora leggere.

Se rimuovi un account, vengono cancellate la password o l'autorizzazione salvata e le sue cartelle,
ma i suoi messaggi restano nell'archivio. I messaggi che nessun altro account contiene non
compaiono più in nessuna cartella e li trovi solo con la ricerca. Cancella prima i messaggi se non
vuoi conservarli.

## Blocca l'archivio e scollega l'unità

Blocca l'archivio quando ti allontani dal computer. Si blocca anche quando chiudi MailStore, e dopo
10 minuti senza attività. Il blocco ferma la sincronizzazione in corso. Puoi bloccare anche un
archivio in chiaro, ma i suoi file restano leggibili.

Blocca l'archivio o chiudi MailStore prima di scollegare l'unità.

Un archivio può essere usato da un solo computer, e da una sola copia di MailStore, alla volta.

## Fai il backup

Un'unità si può rompere o perdere. Tieni una seconda copia su un'altra unità.

1. Blocca l'archivio o chiudi MailStore.
2. Copia l'intera cartella dell'archivio, con tutto il suo contenuto.

Per usare il backup, apri la cartella copiata come archivio, con la password o il codice di recupero
validi quando hai fatto la copia. Una copia fatta prima di un cambio password si apre ancora con la
password vecchia.

Puoi controllare che il database dell'archivio non sia danneggiato. Questo controllo non legge i
file dei messaggi, quindi non dimostra che ogni messaggio sia integro.

## Problemi comuni

**La password di un account viene rifiutata.** Controlla di usare una password per le app dove la
tabella la richiede. Se hai cambiato la password presso il provider, aggiornala nell'account. La
pagina di aiuto del provider dice se l'accesso IMAP va attivato.

**L'archivio è in uso.** Chiudi MailStore sull'altro computer. Dopo un arresto anomalo, aspetta due
minuti. MailStore può quindi proporti di prendere il controllo dell'archivio. Accetta solo se sei
sicuro che nessun'altra copia di MailStore lo stia usando. Se l'archivio risulta ancora in uso anche
se MailStore è chiuso su tutti i computer, cancella il file `.lock` nella cartella dell'archivio.
Può succedere se un computer ha l'orologio sbagliato.

**Un'azione viene rifiutata durante una sincronizzazione.** Aspetta che finisca, oppure annullala.

**La ricerca non trova dei messaggi.** Puoi ricostruire l'indice di ricerca. Può richiedere molto
tempo. Finché non termina, le altre azioni aspettano e l'archivio non si può bloccare, quindi resta
al computer.

**L'archivio occupa troppo spazio.** La cancellazione rimuove i file dei messaggi. Compattando
l'archivio si riduce poi il suo database.

**L'archivio viene da una versione più recente.** Aggiorna MailStore.

## Glossario

- **Archivio:** la cartella in cui MailStore conserva la tua posta.
- **IMAP:** il modo standard con cui un programma legge la posta che sta su un server.
- **Token di accesso:** l'autorizzazione che MailStore conserva dopo l'accesso dal browser.
- **Sincronizzare:** scaricare nell'archivio la posta nuova di un account.
