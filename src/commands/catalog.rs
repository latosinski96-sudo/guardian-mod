use super::Serialize;
#[derive(Copy, Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Spec {
    pub op: &'static str,
    pub slash: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    pub scope: &'static str,
    pub pack: u32,
    pub owner: bool,
    pub write: bool,
    pub mode: &'static str,
    pub fields: &'static str,
    pub number_label: &'static str,
    pub text_label: &'static str,
    pub option_label: &'static str,
}
const SAFETY: u32 = 1;
const LIVE: u32 = 2;
const PERSONAL: u32 = 4;
const OWNER: u32 = 8;
const MOD: &str = "Moderação";
const ROOM: &str = "Sala";
const QUEUE: &str = "Filas";
const EVENT: &str = "Transmissão";
const ROLES: &str = "Cargos";
const CHAT: &str = "Chat e conta";
const TWITCH: &str = "Somente na Twitch";
const BANS: &str = "moderator:manage:banned_users";
const MESSAGES: &str = "moderator:manage:chat_messages";
const CHAT_SETTINGS: &str = "moderator:manage:chat_settings";
const SHIELD: &str = "moderator:manage:shield_mode";
const HELD: &str = "moderator:manage:automod";
const AUTOMOD: &str = "moderator:manage:automod_settings";
const TERMS: &str = "moderator:manage:blocked_terms";
const SUSPICIOUS: &str = "moderator:manage:suspicious_users";
const UNBAN: &str = "moderator:manage:unban_requests";
const RAIDS: &str = "channel:manage:raids";
const POLLS: &str = "channel:manage:polls";
const PREDICT: &str = "channel:manage:predictions";
const MODS: &str = "channel:manage:moderators";
const VIPS: &str = "channel:manage:vips";
const BLOCKS: &str = "user:manage:blocked_users";
const COLOR: &str = "user:manage:chat_color";
const WRITE: &str = "user:write:chat";
macro_rules! c {
    ($op:literal,$slash:literal,$label:literal,$group:expr,$scope:expr,$pack:expr,$owner:expr,$write:expr,$fields:literal,$desc:literal,$number:literal,$text:literal,$option:literal) => {
        Spec {
            op: $op,
            slash: $slash,
            label: $label,
            group: $group,
            description: $desc,
            scope: $scope,
            pack: $pack,
            owner: $owner,
            write: $write,
            mode: "api",
            fields: $fields,
            number_label: $number,
            text_label: $text,
            option_label: $option,
        }
    };
    ($op:literal,$slash:literal,$label:literal,$group:expr,$scope:expr,$pack:expr,$owner:expr,$write:expr,$fields:literal,$desc:literal) => {
        c!(
            $op,
            $slash,
            $label,
            $group,
            $scope,
            $pack,
            $owner,
            $write,
            $fields,
            $desc,
            "Duração em segundos",
            "Mensagem ou motivo",
            "Opção"
        )
    };
}
macro_rules! external {
    ($op:literal,$slash:literal,$label:literal,$desc:literal) => {
        Spec {
            op: $op,
            slash: $slash,
            label: $label,
            group: TWITCH,
            description: $desc,
            scope: "",
            pack: 0,
            owner: false,
            write: false,
            mode: "twitch",
            fields: "",
            number_label: "",
            text_label: "",
            option_label: "",
        }
    };
}
macro_rules! local {
    ($op:literal,$slash:literal,$label:literal,$desc:literal) => {
        Spec {
            op: $op,
            slash: $slash,
            label: $label,
            group: CHAT,
            description: $desc,
            scope: "",
            pack: 0,
            owner: false,
            write: false,
            mode: "local",
            fields: "",
            number_label: "",
            text_label: "",
            option_label: "",
        }
    };
}
const ITEMS:&[Spec]=&[
c!("raid","/raid","Iniciar raid",EVENT,RAIDS,OWNER,true,true,"target","Inicia a contagem de raid no seu canal."),
c!("unraid","/unraid","Cancelar raid",EVENT,RAIDS,OWNER,true,true,"","Cancela a raid que ainda está na contagem."),
c!("shoutout","/shoutout","Dar shoutout",EVENT,"moderator:manage:shoutouts",LIVE,false,true,"target","Divulga outro streamer. O canal de origem precisa estar ao vivo; a Twitch aplica intervalos."),
c!("announce","/announce","Anunciar no chat",EVENT,"moderator:manage:announcements",LIVE,false,true,"text option","Anúncio manual, incluindo em salas de Chat Compartilhado.","","Texto do anúncio","Cor: primary, blue, green, orange ou purple"),
c!("warn","/warn","Avisar usuário",MOD,"moderator:manage:warnings",SAFETY,false,true,"target text","Mostra um aviso; o usuário precisa reconhecê-lo para voltar a conversar."),
c!("timeout","/timeout","Aplicar timeout",MOD,BANS,0,false,true,"target number text","Suspende por 1 segundo a 14 dias. Não é um ban indefinido."),
c!("ban","/ban","Banir usuário",MOD,BANS,0,false,true,"target text","Bane indefinidamente no canal em uso."),
c!("unban","/unban /untimeout","Remover ban ou timeout",MOD,BANS,0,false,true,"target","Remove uma punição já aplicada no canal."),
c!("delete","/delete","Excluir mensagem",MOD,MESSAGES,0,false,true,"selected","Use a seleção recente no Painel. Mensagens protegidas não podem ser excluídas."),
c!("clear","/clear","Limpar chat da Twitch",MOD,MESSAGES,0,false,true,"","Apaga as mensagens visíveis da sala, não apenas a cópia local."),
c!("monitor","/monitor","Monitorar usuário",MOD,SUSPICIOUS,SAFETY,false,true,"target","Marca a conta como monitorada na Twitch."),
c!("restrict","/restrict","Restringir usuário",MOD,SUSPICIOUS,SAFETY,false,true,"target","Marca a conta como restrita na Twitch."),
c!("unrestrict","/unrestrict /unmonitor","Remover marca de suspeita",MOD,SUSPICIOUS,SAFETY,false,true,"target","Remove o status atual de monitorado ou restrito na API."),
c!("chatsettings","","Estado das configurações",ROOM,"",0,false,false,"","Consulta as configurações atuais do chat."),
c!("slow","/slow","Ativar modo lento",ROOM,CHAT_SETTINGS,SAFETY,false,true,"number","Limita a frequência das mensagens: de 3 a 120 segundos."),
c!("slowoff","/slowoff","Desativar modo lento",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Desliga o intervalo de mensagens."),
c!("followers","/followers","Só seguidores",ROOM,CHAT_SETTINGS,SAFETY,false,true,"number","Restringe o chat a seguidores do canal.","Tempo mínimo seguindo (minutos)","",""),
c!("followersoff","/followersoff","Liberar não seguidores",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Desliga a exigência de seguir o canal."),
c!("subscribers","/subscribers","Só inscritos",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Ativa o modo para inscritos do canal."),
c!("subscribersoff","/subscribersoff","Liberar não inscritos",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Desativa o modo para inscritos."),
c!("emoteonly","/emoteonly","Só emotes",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Ativa o modo que aceita apenas emotes."),
c!("emoteonlyoff","/emoteonlyoff","Liberar texto",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Desativa o modo de emotes."),
c!("uniquechat","/uniquechat","Mensagens únicas",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Ativa o filtro de mensagens repetidas."),
c!("uniquechatoff","/uniquechatoff","Desativar mensagens únicas",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Desliga o filtro de mensagens repetidas."),
c!("delay","","Atrasar chat de não moderadores",ROOM,CHAT_SETTINGS,SAFETY,false,true,"number","Use 2, 4 ou 6 segundos."),
c!("delayoff","","Desativar atraso para não moderadores",ROOM,CHAT_SETTINGS,SAFETY,false,true,"","Desliga o atraso configurado."),
c!("shield","/shield","Ativar Modo Escudo",ROOM,SHIELD,SAFETY,false,true,"","Ativa a proteção configurada para o canal na Twitch."),
c!("shieldoff","/shieldoff","Desativar Modo Escudo",ROOM,SHIELD,SAFETY,false,true,"","Desativa a proteção do Modo Escudo."),
c!("shieldstatus","","Consultar Modo Escudo",ROOM,SHIELD,SAFETY,false,false,"","Mostra se o Modo Escudo está ligado."),
c!("pins","","Consultar mensagem fixada",ROOM,MESSAGES,0,false,false,"","Mostra a mensagem fixada atual."),
c!("pin","/pin","Fixar mensagem existente",ROOM,MESSAGES,0,false,true,"selected number","Fixa a seleção do Painel; substitui o pin atual. Sem duração, vale até o fim da live."),
c!("pintext","/pin","Publicar e fixar texto",ROOM,WRITE,LIVE,false,true,"text","Envia e fixa uma nova mensagem manual, inclusive no Chat Compartilhado."),
c!("unpin","/unpin","Desafixar mensagem",ROOM,MESSAGES,0,false,true,"id","Consulte a mensagem fixada antes; use o ID retornado."),
c!("updatepin","","Alterar duração da fixação",ROOM,MESSAGES,0,false,true,"id number","Consulte a fixação primeiro e informe a nova duração."),
c!("held","","Fila retida nesta sessão",QUEUE,HELD,SAFETY,false,false,"","Mostra mensagens recebidas pelo AutoMod enquanto o chat estiver aberto."),
c!("allowautomod","","Aprovar mensagem retida",QUEUE,HELD,SAFETY,false,true,"id","Use somente um ID da fila do canal atual."),
c!("denyautomod","","Rejeitar mensagem retida",QUEUE,HELD,SAFETY,false,true,"id","Use somente um ID da fila do canal atual."),
c!("automod","","Consultar níveis do AutoMod",QUEUE,AUTOMOD,SAFETY,false,false,"","Consulta as categorias e o nível geral."),
c!("automodlevel","","Definir nível geral do AutoMod",QUEUE,AUTOMOD,SAFETY,false,true,"number","Substitui o perfil atual pelo nível geral informado.","Nível geral (0–4)","",""),
c!("terms","","Listar termos bloqueados",QUEUE,TERMS,SAFETY,false,false,"","Mostra termos e IDs retornados para esta sala."),
c!("addterm","","Adicionar termo bloqueado",QUEUE,TERMS,SAFETY,false,true,"text","Inclui uma palavra ou expressão na lista do canal.","","Palavra ou expressão",""),
c!("removeterm","","Remover termo bloqueado",QUEUE,TERMS,SAFETY,false,true,"id","Consulte os termos antes; use o ID retornado."),
c!("unbanrequests","","Consultar pedidos de desbanimento",QUEUE,UNBAN,SAFETY,false,false,"option","Mostra pedidos do canal. O padrão é pending.","","","pending, approved, denied, acknowledged ou canceled"),
c!("approveunban","","Aceitar pedido de desbanimento",QUEUE,UNBAN,SAFETY,false,true,"id text","Use um ID pendente da consulta deste canal."),
c!("denyunban","","Negar pedido de desbanimento",QUEUE,UNBAN,SAFETY,false,true,"id text","Use um ID pendente da consulta deste canal."),
c!("polls","","Consultar enquetes",EVENT,POLLS,OWNER,true,false,"id","Mostra enquetes e seus IDs."),
c!("poll","/poll","Criar enquete",EVENT,POLLS,OWNER,true,true,"text number extra option","Dê um título e 2 a 5 alternativas, uma por linha.","Duração (15–1800 segundos)","Título","Custo de voto adicional em pontos (opcional)"),
c!("endpoll","/endpoll","Encerrar enquete",EVENT,POLLS,OWNER,true,true,"id","Encerra a votação e deixa o resultado visível."),
c!("deletepoll","/deletepoll","Arquivar enquete",EVENT,POLLS,OWNER,true,true,"id","Encerra e oculta a enquete pela API."),
c!("predictions","","Consultar previsões",EVENT,PREDICT,OWNER,true,false,"id","Mostra previsões, seus IDs e os IDs de resultados."),
c!("prediction","/prediction","Criar previsão",EVENT,PREDICT,OWNER,true,true,"text number extra","Dê um título e 2 a 10 resultados possíveis, um por linha.","Janela da previsão (1–1800 segundos)","Título",""),
c!("lockprediction","","Bloquear novas participações",EVENT,PREDICT,OWNER,true,true,"id","Trava a previsão sem escolher um vencedor."),
c!("cancelprediction","","Cancelar previsão",EVENT,PREDICT,OWNER,true,true,"id","Cancela a previsão; a Twitch administra os estornos."),
c!("resolveprediction","","Concluir previsão",EVENT,PREDICT,OWNER,true,true,"id option","Informe a previsão e o resultado vencedor exibidos na consulta.","","","ID da opção vencedora"),
c!("commercial","/commercial","Iniciar anúncio comercial",EVENT,"channel:edit:commercial",OWNER,true,true,"number","Canal ao vivo e elegível. É um anúncio para seus espectadores.","Duração: 30, 60, 90, 120, 150 ou 180 segundos","",""),
c!("marker","/marker","Criar marcador de live",EVENT,"channel:manage:broadcast",OWNER,true,true,"text","Cria um marcador no ponto atual da transmissão.","","Descrição opcional",""),
c!("goals","/goal","Consultar metas da live",EVENT,"channel:read:goals",OWNER,true,false,"","A API consulta metas; a criação e edição ficam no painel da Twitch."),
c!("mods","/mods","Listar moderadores",ROLES,"moderation:read",0,true,false,"","Consulta os moderadores do seu canal."),
c!("mod","/mod","Tornar moderador",ROLES,MODS,OWNER,true,true,"target","Dá a função de moderador no seu canal."),
c!("unmod","/unmod","Remover cargo de moderador",ROLES,MODS,OWNER,true,true,"target","Retira o cargo de moderador do usuário."),
c!("vips","/vips","Listar VIPs",ROLES,VIPS,OWNER,true,false,"","Consulta os VIPs do seu canal."),
c!("vip","/vip","Conceder VIP",ROLES,VIPS,OWNER,true,true,"target","Dá o cargo de VIP conforme as vagas do canal."),
c!("unvip","/unvip","Remover VIP",ROLES,VIPS,OWNER,true,true,"target","Retira o cargo de VIP."),
c!("user","/user","Consultar perfil público",CHAT,"",0,false,false,"target","Consulta o perfil público. Não traz histórico do chat nem notas de moderação."),
c!("blocks","","Listar bloqueios pessoais",CHAT,BLOCKS,PERSONAL,false,false,"","Consulta os bloqueios da própria conta, não os bans do canal."),
c!("block","/block","Bloquear na minha conta",CHAT,BLOCKS,PERSONAL,false,true,"target","Bloqueio pessoal; não pune o usuário no canal."),
c!("unblock","/unblock","Desbloquear na minha conta",CHAT,BLOCKS,PERSONAL,false,true,"target","Desfaz o bloqueio pessoal."),
c!("color","/color","Mudar cor do meu nome",CHAT,COLOR,PERSONAL,false,true,"option","A Twitch aplica as regras de cor da conta.","","","Nome padrão em inglês (ex.: blue) ou #RRGGBB"),
c!("getcolor","","Ver cor do meu nome",CHAT,"",0,false,false,"","Mostra a cor da conta."),
c!("w","/w /whisper","Enviar sussurro",CHAT,"user:manage:whispers",PERSONAL,false,true,"target text","Mensagem privada para a conta especificada, sujeita às regras de entrega da Twitch."),
c!("say","","Enviar mensagem manual",CHAT,WRITE,LIVE,false,true,"text","Publica como sua própria conta. Pode aparecer nas salas de Chat Compartilhado."),
c!("reply","","Responder mensagem selecionada",CHAT,WRITE,LIVE,false,true,"selected text","Responde como sua conta; use a mensagem selecionada no Painel."),
c!("sharedstatus","/sharedchat","Consultar Chat Compartilhado",CHAT,"",0,false,false,"","A API consulta a sessão. Iniciar e encerrar fica na interface da Twitch."),
local!("disconnect","/disconnect","Parar chat no Guardian","Encerra apenas a conexão do Guardian com o chat."),
external!("gift","/gift","Presentear inscrição","Compra e entrega ficam na Twitch."),
external!("vote","/vote","Votar em enquete","A API pública gerencia enquetes, mas não registra votos de espectadores."),
external!("goalmanage","/goal","Criar ou editar meta","O Guardian consulta metas; a edição fica no painel da Twitch."),
external!("me","/me","Mensagem de ação","Sem equivalente direto documentado na API Helix usada neste app."),
external!("rules","/rules","Ver regras do canal","Use a função de regras do chat na Twitch."),
external!("requests","/requests","Fila geral de recompensas","A API não é uma fila universal para recompensas criadas fora do aplicativo que as gerencia."),
external!("shared","/sharedchat","Iniciar ou encerrar Chat Compartilhado","Abra a Twitch para administrar participantes e a sessão."),
external!("notes","/user","Histórico antigo e notas de moderação","Use o cartão de usuário na Visão de Moderador."),
external!("report","","Denunciar à Twitch","Use a denúncia nativa para enviar evidências à Twitch."),
external!("raidnow","","Transferir agora durante uma raid","A página da Twitch oferece Raid Now; a API inicia ou cancela a contagem."),
external!("legacyhost","/host /unhost","Host legado","O modo Host foi descontinuado. Para enviar a audiência, use Raid."),
];

pub(super) fn catalog() -> &'static [Spec] {
    ITEMS
}
