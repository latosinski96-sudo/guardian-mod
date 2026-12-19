'use strict';
(() => {
const app = document.querySelector('#app');
const paths = {
  shield:'<path d="M12 22s7-3 7-9V5l-7-3-7 3v8c0 6 7 9 7 9Z"/><path d="m9 12 2 2 4-4"/>',
  monitor:'<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4m-2-13 5 3-5 3z"/>',
  arrow:'<path d="M4 12h15m-6-6 6 6-6 6"/>',
  home:'<path d="m3 10 9-7 9 7v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M9 21v-7h6v7"/>',
  grid:'<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>',
  eye:'<path d="M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6Z"/><circle cx="12" cy="12" r="2.5"/>',
  key:'<circle cx="8" cy="15" r="4"/><path d="m11 12 8-8m-4 4 3 3m0-6 3 3"/>',
  chat:'<path d="M21 11.5a7.5 7.5 0 0 1-7.5 7.5H7l-4 3v-6a7.5 7.5 0 0 1 7.5-12h3a7.5 7.5 0 0 1 7.5 7.5Z"/><path d="M8 11.5h8"/>',
  person:'<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>',
  trash:'<path d="M4 7h16m-14 0 1 14h10l1-14M9 7V4h6v3m-5 4v6m4-6v6"/>',
  refresh:'<path d="M20 7v5h-5M4 17v-5h5m10-2a7 7 0 0 0-12-4m-2 8a7 7 0 0 0 12 4"/>',
  stop:'<rect x="6" y="6" width="12" height="12" rx="2"/>',
  terminal:'<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m7 9 3 3-3 3m6 0h4"/>',
  clock:'<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  block:'<circle cx="12" cy="12" r="9"/><path d="m6 6 12 12"/>',
};
const icon = k => '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">'+(paths[k] || '')+'</svg>';
const escapeMap = { '&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#39;' };
const e = s => String(s ?? '').replace(/[&<>"']/g, x => escapeMap[x]);
const ava = (s, cls='avatar') => '<span class="'+cls+'">'+e(Array.from(String(s ?? ''))[0]?.toUpperCase() || '•')+'</span>';
const btn = (label, action, opts={}) => '<button type="button" class="btn '+(opts.class||'')+'" data-op="'+action+'"'+
  (opts.id===undefined?'':' data-id="'+e(opts.id)+'"')+(opts.code===undefined?'':' data-code="'+e(opts.code)+'"')+
  (opts.disabled?' disabled':'')+(opts.focus?' autofocus':'')+(opts.iconOnly?' aria-label="'+e(label)+'" title="'+e(label)+'"':'')+'>'+(opts.icon?icon(opts.icon):'')+(opts.iconOnly?'':e(label))+'</button>';
const box = (title,inside,side='',cls='',hint='') => '<section class="box '+cls+'"><header class="box-top"><div><h2>'+title+'</h2>'+
  (hint?'<p>'+e(hint)+'</p>':'')+'</div>'+side+'</header>'+inside+'</section>';
const tag = (value, cls='') => '<span class="tag '+cls+'"><span class="dot"></span>'+e(value)+'</span>';
const empty = (sym,title,body) => '<div class="empty"><span class="mark">'+icon(sym)+'</span><h2>'+e(title)+'</h2><p>'+e(body)+'</p></div>';
let state = {page:0};
let draft = {};
let cmdChoice = '';
let cmdGroup = 'Principais';
let cmdEdit = {};
let cmdPacks = 0;
let lastPage = -1;
let lastTicket;
let host = Boolean(window.ipc && typeof window.ipc.postMessage === 'function');
function send(op, args={}) {
  if(host) window.ipc.postMessage(JSON.stringify({op,...args}));
}
function top(k,title,sub,buttons='') {
  return '<header class="top"><div><div class="kicker">'+e(k)+'</div><h1 tabindex="-1">'+e(title)+'</h1><p class="sub">'+e(sub)+'</p></div>'+
    (buttons?'<div class="btns">'+buttons+'</div>':'')+'</header>';
}
function launch() {
  return '<main class="landing" aria-label="Escolha de sessão"><div class="launches">'+
    [[1,'Meu canal (Streamer)','monitor'],[2,'Moderação','shield']].map(([key,t,k])=> '<button type="button" class="launch" data-op="entry" data-code="'+key+'"><span class="mark">'+icon(k)+'</span><span>'+t+'</span><span class="arr">'+icon('arrow')+'</span></button>').join('')+
    '</div></main>';
}
function shell(s, content) {
  const nav = [[0,'Início','home'],[2,'Painel','grid']];
  if(s.channel) nav.push([s.own?4:6,s.own?'Banidos':'Desbanir','shield']);
  nav.push([7,'Comandos','terminal'],[3,'Revisões','eye'],[1,'Conexão','key']);
  return '<div class="shell"><aside class="side"><div class="brand"><span class="mark">'+icon('shield')+
   '</span><span>Guardian Mod<small>Central Web · 0.7.1</small></span></div><nav class="nav" aria-label="Menu">'+
   nav.map(([p,label,k])=>'<button type="button" data-op="navigate" data-code="'+p+'" aria-current="'+(p===s.page)+'" aria-label="'+e(label)+'" title="'+e(label)+'"'+(s.busy||(p===0&&s.active)?' disabled':'')+'>'+
     icon(k)+'<span class="nav-label">'+e(label)+'</span>'+(p===3&&s.reviewCount?'<span class="nav-count">'+e(s.reviewCount)+'</span>':'')+'</button>').join('')+
   '</nav><div class="identity"><small>Conta Twitch</small><b>'+e(s.connected?'@'+s.account:'Não conectada')+'</b></div></aside>'+
   '<main class="workspace"><div>'+content+'<footer class="foot" role="status">'+e(s.status)+(s.pending?' · Aguardando a resposta da Twitch.':'')+
   (s.busy&&!s.pending?' '+btn('Cancelar operação','cancel',{class:'ghost'}):'')+'</footer></div></main></div>';
}
function connect(s) {
  const options = btn('Experimentar sem login','navigate',{code:2,disabled:s.busy,icon:'eye'});
  let signIn;
  if (s.connected) {
    signIn = '<div class="stack"><div>'+tag('Conta conectada','ok')+'</div><p>Você está conectado como <strong>@'+e(s.account)+'</strong>.</p><div>'+btn('Desconectar conta','logout',{disabled:s.active||s.busy})+'</div></div>';
  } else {
    signIn = '<div class="stack"><label for="client">Client ID público da Twitch<input id="client" autocomplete="off" spellcheck="false" maxlength="128" value="'+e(draft.client)+'" placeholder="Cole seu Client ID"'+(s.busy?' disabled':'')+'></label><p>Use o Client ID do seu aplicativo público. Não cole o Client Secret.</p>'+packChoices(s)+'<div>'+btn('Conectar Twitch','login',{class:'primary',icon:'key',disabled:s.busy})+'</div></div>';
  }
  const activation = s.busy && s.code && s.code !== '—' ?
    '<div class="callout"><h2>Ative sua conta na Twitch</h2><samp class="code">'+e(s.code)+'</samp><p>Selecione e copie o código acima. A autorização acontece no site oficial.</p><div>'+btn('Abrir Twitch','activate',{class:'primary',icon:'arrow'})+'</div></div>':'';
  const prefs = '<div class="stack">'+
    '<label class="check"><input type="checkbox" data-toggle="manual" '+(s.manual?'checked ':'')+(!s.connected||!s.channel||s.active||s.busy?'disabled':'')+'><span><strong>Habilitar ações manuais</strong><br>Selecione um canal e pare o chat antes de mudar este controle. Cada ação pede confirmação.</span></label>'+
    '<label class="check"><input type="checkbox" id="repeat" '+((draft.repeat??s.repeat)?'checked ':'')+(s.active||s.busy?'disabled':'')+'> Sinalizar mensagens repetidas</label>'+
    '<label for="domains">Domínios bloqueados<textarea id="domains" maxlength="4096" placeholder="Ex.: exemplo.test"'+(s.active||s.busy?' disabled':'')+'>'+e(draft.domains??s.domains)+'</textarea></label><div>'+btn('Salvar preferências','save',{disabled:s.active||s.busy})+'</div></div>';
  return top('Conta e permissões','Conexão Twitch',s.role===1?'Sessão do streamer.':'Sessão de moderação.',options)+
    '<div class="columns">'+box('Sua conta','<div class="box-body stack">'+signIn+activation+'</div>')+box('Preferências','<div class="box-body">'+prefs+'</div>')+'</div>';
}
function packChoices(s) {
  const flags=[[1,'Proteção e AutoMod'],[2,'Shoutout, anúncios e publicações manuais'],[4,'Cor, bloqueios e sussurros']];
  if(s.role===1) flags.push([8,'Raid, ferramentas de live e gestão de cargos (meu canal)']);
  return '<fieldset class="packs"><legend>Permissões opcionais</legend><p>Marque só os recursos que pretende usar.</p>'+flags.map(([bit,t])=>
    '<label class="check"><input type="checkbox" data-pack="'+bit+'" '+((cmdPacks&bit)?'checked ':'')+(s.busy?'disabled':'')+'>'+e(t)+'</label>').join('')+'</fieldset>';
}
function channels(s) {
  return top('Escolha de sessão','Canais que você modera','Escolha em qual canal abrir o painel.',
    btn('Listar meus canais moderados','list_channels',{class:'primary',icon:'refresh',disabled:s.busy||s.active}))+
    box('Canais moderados','<div class="box-body">'+(s.channels.length?s.channels.map(c=>'<button class="channel-line" data-op="choose_channel" data-id="'+e(c.id)+'"'+(s.busy||s.active?' disabled':'')+'>'+ava(c.name)+'<b>@'+e(c.name)+'</b>'+icon('arrow')+'</button>').join(''):
      empty('monitor','Nenhum canal na lista',s.channelStatus))+'</div>');
}
function panel(s) {
  const live=s.active && s.chatState==='Online';
  const can=!s.busy && !s.protected && (s.demo || (live && s.manual && s.connected));
  const header=top('Central de moderação','Painel do chat',s.channel?'Canal selecionado: @'+s.channel:'Monitore, selecione e modere sem digitar comandos.',
    (!s.active?btn('Experimentar painel','demo',{icon:'eye',disabled:s.busy}):'')+
    btn(s.active?'Parar chat':s.channel?'Abrir chat':'Escolher sessão','chat',{class:'primary',icon:s.active?'stop':'chat',disabled:s.pending||(!s.active&&s.busy)}));
  const strip='<div class="strip">'+tag(s.demo?'Demonstração':live?'Chat online':s.active?s.chatState:'Chat offline',live?'ok':s.demo?'warn':'')+
    tag(s.manual&&!s.demo?'Ações manuais':'Observação',s.manual&&!s.demo?'warn':'')+
    '<span>'+e(s.demo?'Dados fictícios. Nenhuma ação é enviada à Twitch.':s.channel?'Sessão em @'+s.channel:'Nenhuma sessão ativa')+'</span></div>';
  const people='<div class="scroll" data-scroll="people">'+(s.people.length?s.people.map(p=>
    '<button class="person '+(s.selected===p.id?'chosen':'')+'" data-op="select_person" data-id="'+e(p.id)+'"'+(s.busy?' disabled':'')+'>'+ava(p.name)+'<b>@'+e(p.name)+'</b></button>').join(''):
    empty('person','Nenhum participante','Aqui aparecem pessoas conectadas ao chat, não todos os espectadores.'))+'</div>';
  const chat='<div class="scroll" data-scroll="chat">'+(s.chat.length?s.chat.map(m=>
    '<button class="message '+(s.message===m.id&&m.id?'chosen':'')+'" data-op="select_message" data-id="'+e(m.id)+'"'+(!m.id||s.busy?' disabled':'')+'>'+ava(m.name)+'<span><b class="name">@'+e(m.name)+'</b><p>'+e(m.body)+'</p></span></button>').join(''):
    empty('chat','Nenhuma mensagem','Abra o chat ou experimente o painel com mensagens fictícias.'))+'</div>';
  let actions;
  if(!s.selected) actions=empty('shield','Selecione uma pessoa','Clique num nome ou numa mensagem para ver as ações.');
  else {
    const commands=s.punished?[[4,'Remover punição','shield']]:[[1,'Timeout de 1 min','clock'],[2,'Timeout de 10 min','clock'],[3,'Banir usuário','block'],[5,'Excluir mensagem','trash']];
    actions='<div class="box-body actions"><div class="row">'+ava(s.selectedName)+'<b>@'+e(s.selectedName)+'</b></div>'+
      (s.message?'<div class="quote">'+e(s.messageText)+'</div>':'')+
      commands.map(([code,title,k])=>btn(title,'stage_panel',{code,icon:k,class:code===3?'danger':'',disabled:!can||(code===5&&!s.message)})).join('')+
      (s.demo?'<p>Esses botões simulam a confirmação, sem conexão com a Twitch.</p>':!can?'<p>'+e(s.protected?'Conta protegida ou mensagem de outro canal.':'Conecte o chat e habilite ações manuais em Conexão.')+'</p>':'')+
      btn('Limpar seleção','clear_selection',{class:'ghost',disabled:s.busy})+'</div>';
  }
  return header+strip+'<div class="panel-grid">'+
    box('Participantes',people,btn('Atualizar participantes','roster',{icon:'refresh',iconOnly:true,disabled:!live||s.busy}),'people-box','No chat, não nas visualizações')+
    box('Chat ao vivo',chat,tag(s.chat.length+' recentes'),'chat-box','Mais recentes primeiro')+
    box('Ações',actions,'','actions-box','Controle manual')+'</div>';
}
function reviews(s) {
  return top('Triagem','Revisões','Sugestões por regras. Nada é aplicado automaticamente.')+
    '<div class="columns">'+box('Próxima revisão','<div class="box-body stack">'+(s.review?
      '<div class="quote">'+e(s.reviewText)+'</div><div class="btns">'+btn('Ignorar','dismiss',{id:s.reviewId,disabled:s.busy})+
      btn('Excluir mensagem','stage_review',{id:s.reviewId,code:1,disabled:!s.manual||!s.active||s.busy})+
      btn('Timeout de 1 min','stage_review',{id:s.reviewId,code:2,disabled:!s.manual||!s.active||s.busy})+'</div>':
      empty('eye','Sem revisões pendentes','As sugestões aparecem aqui quando as regras sinalizarem algo.'))+'</div>',tag(s.reviewCount+' na fila'))+
      box('Atividade','<div class="scroll" data-scroll="log"><pre class="log">'+e(s.activity)+'</pre></div>',btn('Limpar','clear_log',{disabled:s.busy}))+'</div>';
}
function bans(s) {
  return top('Moderação','Banidos','Punições ativas de @'+s.channel+'. O motivo exibido vem da Twitch.',
    btn('Atualizar lista','refresh_bans',{class:'primary',icon:'refresh',disabled:s.busy}))+
    box('Punições ativas','<div class="box-body">'+(s.bans.length?s.bans.map(b=>
    '<article class="ban"><h2>@'+e(b.name)+'</h2><p>'+e(b.kind)+' · '+e(b.expiry)+' · '+e(b.moderator)+'</p><p>'+e(b.reason)+'</p>'+
    btn('Remover punição','stage_ban',{id:b.id,disabled:!s.manual||s.busy})+'</article>').join(''):empty('shield','Nenhuma punição exibida',s.bansStatus))+'</div>');
}
function unban(s) {
  return top('Moderação','Desbanir em @'+s.channel,'Busque o login exato. A Twitch verifica se você tem permissão.')+
    box('Buscar conta','<div class="box-body stack"><label for="login">Usuário da Twitch<input id="login" maxlength="64" placeholder="@usuário" value="'+e(draft.login)+'"></label><div class="btns">'+
      btn('Buscar conta exata','lookup',{class:'primary',disabled:!s.manual||s.busy})+
      (s.resolved?btn('Remover punição de @'+s.resolved,'stage_exact',{id:s.resolved,disabled:!s.manual||s.busy}):'')+'</div>'+
      (!s.manual?'<p>Habilite ações manuais em Conexão.</p>':'')+'</div>');
}
const quickOps=['shoutout','raid','unraid','announce','warn','timeout','ban','unban','delete','pin','clear','slow','slowoff','shield','shieldoff','poll'];
const shortNames={
  shoutout:'Shoutout',raid:'Raid',unraid:'Cancelar raid',announce:'Anúncio',warn:'Avisar',
  timeout:'Timeout',ban:'Banir',unban:'Desbanir',delete:'Excluir mensagem',pin:'Fixar mensagem',
  clear:'Limpar chat da Twitch',slow:'Modo lento',slowoff:'Desligar modo lento',shield:'Modo Escudo',
  shieldoff:'Desligar Modo Escudo',poll:'Criar enquete'
};
const commandName = c => shortNames[c.op] || c.label;
function commands(s) {
  const data=s.commands || {items:[],demo:false,held:[],scopes:[]};
  const groups=['Principais',...new Set(data.items.map(c=>c.group))];
  const items=cmdGroup==='Principais'?quickOps.map(op=>data.items.find(c=>c.op===op)).filter(Boolean):data.items.filter(c=>c.group===cmdGroup);
  const selected=items.find(c=>c.op===cmdChoice);
  const categories=groups.map(g=>'<button type="button" class="btn command-category" data-op="cmd_group" data-id="'+e(g)+'" aria-pressed="'+(g===cmdGroup)+'">'+e(g)+'</button>').join('');
  const buttons=items.map(c=>'<button type="button" class="btn command-button" data-op="cmd_pick" data-id="'+e(c.op)+'" aria-pressed="'+(c.op===cmdChoice)+'" title="'+e(c.slash?c.slash+' · '+c.description:c.description)+'">'+e(commandName(c))+'</button>').join('');
  const brief=data.demo?'Simulação':'@'+s.channel;
  const context=(data.demo||s.channel)?tag(brief,data.demo?'warn':'ok'):'';
  const result=data.result;
  const resultBlock=result?'<div class="command-feedback" role="status"><p>'+e(result.message)+'</p>'+
    (result.data!=null?'<pre class="log">'+e(JSON.stringify(result.data,null,2))+'</pre>':'')+'</div>':'';
  return '<section class="command-page" aria-label="Comandos"><header class="cmd-head"><h1 tabindex="-1">Comandos</h1><div class="btns">'+context+
    btn(data.demo?'Sair da simulação':'Simular comandos','cmd_demo',{code:data.demo?0:1,icon:'eye',disabled:s.busy, class:data.demo?'primary':'ghost'})+
    '</div></header><div class="command-sheet"><div class="command-categories" aria-label="Categorias">'+categories+'</div>'+
    '<div class="command-buttons" aria-label="Ações">'+buttons+'</div>'+
    (selected?commandFields(s,data,selected):'')+resultBlock+'</div></section>';
}
function commandFields(s,data,c) {
  const title='<h2>'+e(commandName(c))+'</h2>';
  if(c.mode==='twitch')return '<section class="command-entry">'+title+'<div class="btns">'+
    btn('Abrir Twitch','cmd_help',{code:1,icon:'arrow',disabled:s.pending})+btn('Ver comandos oficiais','cmd_help',{code:0,disabled:s.pending})+'</div></section>';
  if(c.mode==='local')return '<section class="command-entry">'+title+'<div class="btns">'+
    btn('Parar chat','cmd_disconnect',{disabled:!s.active||s.pending})+'</div></section>';
  const f=new Set(c.fields.split(' '));
  const field=(id,label,hint='',multi=false,limit=120)=>'<label class="command-input '+(multi?'command-multi':'')+'" for="cmd-'+id+'">'+e(label)+(multi?
    '<textarea id="cmd-'+id+'" rows="2" maxlength="'+limit+'" placeholder="'+e(hint)+'">'+e(cmdEdit[id])+'</textarea>':
    '<input id="cmd-'+id+'" '+(id==='number'?'type="number" min="0" step="1"':'autocomplete="off" spellcheck="false" maxlength="'+limit+'"')+' placeholder="'+e(hint)+'" value="'+e(cmdEdit[id])+'">')+'</label>';
  const reason=s.busy?'Aguarde a operação atual.':data.demo?'':!s.channel?'Conecte um canal ou entre na simulação.':
    c.owner&&!s.own?'Use Meu canal (Streamer).':c.scope&&!data.scopes.includes(c.scope)?'Autorize o pacote deste comando em Conexão.':
    c.write&&!s.manual?'Habilite ações manuais em Conexão.':f.has('selected')&&!data.selection?'Selecione uma mensagem no Painel.':'';
  const fields=(f.has('target')?field('target','Usuário ou canal','@nickname',false,64):'')+
    (f.has('id')?field('id','ID do item','Use o ID exibido na consulta',false,110):'')+
    (f.has('text')?field('text',c.textLabel||'Texto','',true,2200):'')+
    (f.has('number')?field('number',c.numberLabel||'Duração'):'')+
    (f.has('option')?field('option','Opção',c.optionLabel||'',false,128):'')+
    (f.has('extra')?field('extra','Alternativas','Uma por linha',true,2048):'');
  return '<section class="command-entry">'+title+(fields?'<div class="command-inputs">'+fields+'</div>':'')+
    '<div class="btns">'+btn(c.write?'Revisar ação':'Consultar','cmd_stage',{id:c.op,class:'primary',disabled:Boolean(reason)})+
    (reason?'<p class="command-feedback-note">'+e(reason)+'</p>':'')+'</div></section>';
}
function modal(i) {
  return '<dialog aria-labelledby="dialog-title"><div class="stack"><div class="kicker">Confirmação manual</div><h2 id="dialog-title">'+e(i.label)+'</h2><p>Canal <strong>@'+e(i.channel)+'</strong></p><div class="quote">'+e(i.target)+'</div><div class="btns">'+
    btn('Voltar',i.command?'cmd_cancel':'unstage',{focus:true})+btn(i.demo?'Confirmar simulação':'Confirmar ação',i.command?'cmd_commit':'confirm',{class:'danger',code:i.ticket})+'</div></div></dialog>';
}
function draw() {
  const s=state, active=document.activeElement;
  const focus=active?.id||'';
  const op=active?.dataset?.op, id=active?.dataset?.id, n=active?.dataset?.code;
  const selection=focus && typeof active.selectionStart==='number'?[active.selectionStart,active.selectionEnd]:null;
  const sc=Object.fromEntries(Array.from(app.querySelectorAll('[data-scroll]'),v=>[v.dataset.scroll,v.scrollTop]));
  const currentIntent=s.commands?.intent||s.intent;
  const pageChanged=lastPage!==s.page, newModal=currentIntent&&lastTicket!==currentIntent.ticket;
  if(pageChanged){delete draft.login;if(s.page===7){cmdChoice='';cmdEdit={};cmdGroup='Principais';}lastPage=s.page;}
  app.innerHTML=(s.page===0?launch():shell(s,({1:connect,2:panel,3:reviews,4:bans,5:channels,6:unban,7:commands}[s.page]||connect)(s)))+
    (s.commands?.intent?modal({...s.commands.intent,command:true}):s.intent?modal(s.intent):'');
  if(!pageChanged) for(const a of app.querySelectorAll('[data-scroll]')) a.scrollTop=sc[a.dataset.scroll]||0;
  const dlg=app.querySelector('dialog');
  if(dlg){dlg.showModal();dlg.addEventListener('cancel',ev=>{ev.preventDefault();send(s.commands?.intent?'cmd_cancel':'unstage');}, {once:true});}
  lastTicket=currentIntent?.ticket;
  if(newModal) return;
  if(pageChanged && s.page!==0){app.querySelector('h1')?.focus({preventScroll:true});return;}
  let target=focus?document.getElementById(focus):null;
  if(!target && op) target=Array.from(app.querySelectorAll('[data-op]')).find(x=>x.dataset.op===op&&x.dataset.id===id&&x.dataset.code===n);
  if(target&&!target.disabled){target.focus({preventScroll:true});if(selection)target.setSelectionRange(...selection);}
}
window.guardianState = next => { state=next; draw(); };
app.addEventListener('input',ev=>{
  const el=ev.target;
  if(['client','domains','login'].includes(el.id)) draft[el.id]=el.value;
  if(el.id==='repeat') draft.repeat=el.checked;
  if(el.id.startsWith('cmd-'))cmdEdit[el.id.slice(4)]=el.value;
});
app.addEventListener('change',ev=>{
  if(ev.target.dataset.toggle==='manual')send('manual',{enabled:ev.target.checked});
  if(ev.target.dataset.pack){const v=Number(ev.target.dataset.pack);cmdPacks=ev.target.checked?cmdPacks|v:cmdPacks&~v;}

});
app.addEventListener('click',ev=>{
  const b=ev.target.closest('[data-op]');
  if(!b||b.disabled)return;
  const {op,id,code}=b.dataset;
  if(op==='entry') send(op,{role:Number(code)});
  else if(op==='navigate') send(op,{page:Number(code)});
  else if(op==='confirm') send(op,{ticket:Number(code)});
  else if(op==='login') send(op,{client:document.querySelector('#client')?.value.trim()||'',packs:state.role===1?cmdPacks:(cmdPacks&7)});
  else if(op==='cmd_group'){cmdGroup=id;cmdChoice='';cmdEdit={};draw();}
  else if(op==='cmd_pick'){
    if(cmdChoice===id)return;
    cmdChoice=id;cmdEdit={};draw();
    app.querySelector('.command-entry input,.command-entry textarea')?.focus({preventScroll:true});
  }
  else if(op==='cmd_demo')send(op,{enabled:Number(code)===1});
  else if(op==='cmd_commit')send(op,{ticket:Number(code)});
  else if(op==='cmd_help')send(op,{panel:Number(code)===1});
  else if(op==='cmd_stage'){
    const input={};
    for(const name of ['target','text','id','option','extra','number']){
      const el=document.getElementById('cmd-'+name);
      if(!el)continue;
      if(name==='number'){
        if(el.value==='')continue;
        const n=Number(el.value);
        if(!Number.isSafeInteger(n)||n<0||n>4294967295){el.reportValidity();el.focus();return;}
        input[name]=n;
      }else input[name]=el.value.trim();
    }
    send(op,{command:id,input});
  }
  else if(op==='save') send(op,{domains:document.querySelector('#domains').value,repeat:document.querySelector('#repeat').checked});
  else if(op==='lookup') send(op,{login:document.querySelector('#login').value});
  else if(op.startsWith('stage_'))send('stage',{kind:op.slice(6),code:Number(code||0),id:id||''});
  else if(id!==undefined)send(op,{id});
  else send(op);
});
if(host){draw();send('ready');}
else app.innerHTML='<main class="landing"><div class="callout"><h1>Guardian Mod</h1><p>Abra TESTAR-WEB.bat para usar este painel dentro do aplicativo.</p></div></main>';

})();
