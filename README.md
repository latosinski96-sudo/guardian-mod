# Guardian Mod — Twitch Chat Moderation Tool

[![Made with Slint](docs/MadeWithSlint-logo-whitebg.png)](https://slint.dev/)

**A free, independent Twitch chat moderation dashboard for Windows x64.** Built for streamers and channel moderators who prefer visual controls over typing chat commands.

**Painel gratuito de moderação de chat da Twitch**, para streamers e moderadores que querem gerenciar a live usando botões, sem precisar decorar comandos.

**Version / Versão:** 0.7.1 · Experimental preview / Prévia experimental

## Features / Recursos

| English | Português |
| --- | --- |
| Twitch chat viewer and connected chat participants | Chat ao vivo e lista de participantes conectados |
| Manual ban, unban, timeout and message deletion | Banimento, desbanimento, timeout e exclusão manual de mensagens |
| Chat moderation controls and AutoMod review | Controles de moderação e revisão do AutoMod |
| Raid and shoutout controls | Comandos de raid e shoutout |
| Streamer and moderator modes | Sessões de streamer e moderador |
| Twitch OAuth with a public Client ID | Autenticação Twitch com Client ID público |
| Demo mode with simulated data | Modo demonstração com dados fictícios |

Availability depends on Twitch permissions, selected scopes and channel role. Guardian Mod is a manual moderation tool, not a Twitch bot. It is not affiliated with Twitch and does not automate punishments.

## Getting started (English)

1. [Download the source code](https://github.com/latosinski96-sudo/guardian-mod/archive/refs/heads/main.zip) or clone this repository.
2. Install Rust (MSVC), Visual Studio C++ Build Tools with Windows SDK, and Microsoft Edge WebView2 Runtime.
3. Run `TESTAR-WEB.bat` to try the dashboard. Choose your streamer or moderator session and use demo mode before connecting.
4. [Register your own Public Twitch application](https://dev.twitch.tv/docs/authentication/register-app/) and use its Client ID. No Client Secret is needed.
5. Connect your own Twitch account. Select your channel or a channel you moderate; manual actions require explicit confirmation.

Build with `COMPILAR.bat` (output: `target\\release\\guardian-mod.exe`). Run `TESTES.bat` for local tests. This is experimental source code; live Twitch authentication and API actions have not been validated in this release package.

## Sobre o Guardian Mod (PT-BR)

Versão experimental para Windows x64. O painel usa HTML, CSS e JavaScript dentro da própria janela do app, via [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) e Wry. Os arquivos visuais estão incorporados no executável. Não sobe servidor local, não publica site e não abre o navegador para mostrar o painel. As ligações de estado da versão anterior continuam usando [Slint 1.12.1](https://github.com/slint-ui/slint/releases/tag/v1.12.1) internamente, sem mostrar a janela Slint no Windows.

Painel independente de moderação para Twitch. Não é um produto oficial da Twitch. Use uma única conta Twitch para moderar seu próprio canal ou um canal que você já modera. Não usa conta de bot, IA, modelos, servidor local, LM Studio ou GPU. Só publica mensagens por ação manual confirmada, quando essa permissão foi autorizada. Não aplica punições automaticamente.

## Primeira execução

1. Extraia o ZIP para uma pasta nova. Esta entrega é código-fonte, não um executável pronto. Para compilar no Windows x64, instale Rust estável (MSVC), as ferramentas C++ do Visual Studio com o Windows SDK e o Microsoft Edge WebView2 Runtime. O Runtime normalmente já está instalado; se faltar, baixe-o no link oficial acima.
2. Execute **TESTAR-WEB.bat**. A tela inicial mostra só **Meu canal (Streamer)** e **Moderação**. Para experimentar sem conectar, escolha uma opção, abra **Painel** e clique em **Experimentar painel** para ver participantes e mensagens fictícias. Selecione uma mensagem ou pessoa para testar a confirmação. Na demonstração, o resultado é simulado: não há conexão nem ação real na Twitch.
3. Em **Conexão**, informe o Client ID de um aplicativo **Public** da Twitch ([cadastro](https://dev.twitch.tv/docs/authentication/register-app/)). Clique em **Conectar Twitch** e autorize sua própria conta no navegador. Não use Client Secret. O código aparece em um cartão acima das configurações. Copie-o (Ctrl+C), clique em **Abrir Twitch** e cole o código na página oficial. O token fica em memória; conecte novamente se expirar.
4. **Meu canal (Streamer)** leva ao painel do seu canal. Em **Moderação**, clique em **Listar meus canais moderados** e selecione um canal retornado pela Twitch. Para escolher outro modo, pare o chat e volte pelo botão **Início**.
5. Clique em **Abrir chat**. Para habilitar **Habilitar ações manuais**, pare o chat e marque a opção na aba **Conexão**. O padrão é modo observação. Pare o chat antes de trocar de sessão; a troca também volta ao modo observação.

## Sessão Moderador de chat

Depois de escolher o canal, o painel lê o chat do canal escolhido, mas executa ações com a sua própria conta. A Twitch verifica suas permissões. Confira sempre o canal mostrado no topo e nas confirmações.

A lista completa de banidos é exclusiva do dono do canal. Em **Desbanir**, com ações manuais ativadas, busque o nome exato da conta, confira a pessoa e o canal e confirme. O app não remove uma punição só por buscar uma conta.

## Confirmação de ações e sessão

- Antes de confirmar uma ação, você pode voltar. Depois de confirmar, o app aguarda a resposta da Twitch. Se a resposta não confirmar a ação, confira o canal antes de tentar de novo.
- O app revalida a sessão periodicamente, mesmo com o chat fechado. Se a Twitch confirmar que a autorização não é mais válida, o app encerra a sessão, limpa os dados exibidos e pede nova conexão.

## Painel

- À esquerda: participantes conectados ao chat, não uma lista de todos os espectadores. A Twitch atualiza essa lista com atraso. O app indica quando recebeu lista parcial. Na sessão **Meu canal**, na aba **Banidos**, clique em **Atualizar lista** após conectar sua conta. Você pode consultar mesmo sem abrir o chat. Cada cartão mostra a punição ativa, o moderador, a expiração e o motivo retornado pela Twitch, quando existir. Para remover uma punição, habilite ações manuais e confirme o alvo. Punições antigas já encerradas não fazem parte da lista.
- No meio: clique em uma mensagem para selecionar o texto e seu autor. À direita: exclusão da mensagem selecionada, timeout de 1 ou 10 minutos, banimento ou remoção da punição, conforme a seleção. Cada ação exige confirmação. O app usa a conta conectada e o canal selecionado.
- Em **Revisões**, regras opcionais sinalizam três mensagens repetidas da mesma pessoa em 20 segundos ou links para domínios configurados. Nenhum link é visitado. A revisão expira após três minutos e não pune por conta própria.
- As preferências ficam em `guardian-mod-web-settings.json`, separado da versão estável. A edição de teste só lê ou grava o seu próprio arquivo ao rodar no Windows. Não inclua configurações pessoais num ZIP público. O app não precisa das pastas de modelos/motor nem grava o token nas preferências. A lista de chat e o histórico visual da sessão ficam em memória.

**COMPILAR.bat** gera `target\release\guardian-mod.exe`; **TESTES.bat** roda os testes. A versão é para teste. Use o painel de demonstração antes de conectar; o login e as chamadas reais da Twitch não foram validados neste pacote.

### Verificações desta prévia

- `cargo test --locked`: rotas, permissões, vínculo com canal, simulação e confirmação são testados sem login real.
- `python tests/web_preview.py`: teste da interface em Chromium com dados fictícios, em 1280, 820 e 430 px. Esse teste não usa a Twitch nem substitui a validação no WebView2 do Windows.


## Central de comandos (0.7.1)

- Abra **Comandos** no menu e clique no botão da ação, por exemplo **Raid** ou **Shoutout**. Os botões estão agrupados por assunto e só aparecem os campos necessários à ação selecionada. Não há lista lateral, busca nem painel de descrição. **Simular comandos** permite testar a confirmação com dados fictícios. Nada é publicado no modo de simulação.
- Para uso real, escolha o canal e habilite **Ações manuais** em **Conexão** antes de abrir o chat. No login, selecione os pacotes opcionais: **Proteção e AutoMod**, **Shoutout, anúncios e publicações manuais**, **Cor, bloqueios e sussurros** ou **Raid, transmissão e cargos**. Para trocar permissões, desconecte e faça uma nova autorização. O pacote do dono só é solicitado em **Meu canal (Streamer)**.
- **Raid** inicia a contagem na Twitch; não transfere imediatamente. **Cancelar raid** funciona enquanto a solicitação ainda estiver pendente. **Shoutout** não é raid; exige live ativa e respeita os intervalos da Twitch. Não repetimos automaticamente envios não confirmados.
- Para excluir, fixar ou responder a mensagem existente, selecione a mensagem no **Painel**, depois abra **Comandos**. Mensagens compartilhadas de outro canal e mensagens protegidas não são aceitas como alvo de seleção.
- Para remover termos, desafixar e aprovar/negar pedido de desbanimento, consulte primeiro a lista correspondente no canal atual e use o ID exibido. Para AutoMod, mantenha o chat aberto: só mensagens recebidas na fila da sessão podem ser decididas. Não é um histórico.
- Itens **Somente na Twitch** não são executados pelo Guardian. Presentear inscrição, votar, editar metas, administrar Chat Compartilhado, ver histórico antigo ou denunciar exigem a interface da Twitch.
- O Chat Compartilhado pode ampliar o público de mensagens publicadas manualmente pelo app. Confira o canal, o destinatário e o texto na confirmação.
- Nenhum teste abre uma raid, publica anúncio ou modifica um canal real. Os testes de interface usam dados fictícios.

Referências oficiais: [Comandos do chat](https://help.twitch.tv/s/article/chat-commands?language=pt_BR), [Referência da API](https://dev.twitch.tv/docs/api/reference/), [Raid](https://dev.twitch.tv/docs/api/raids/), [Escopos](https://dev.twitch.tv/docs/authentication/scopes/) e [AutoMod EventSub](https://dev.twitch.tv/docs/eventsub/reference/automod/).
