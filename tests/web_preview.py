"""Check the WebView front end using an offline fixture, never contacting Twitch.

Requires Playwright's Python package and Chromium. Run from the project with
CHROMIUM_PATH set if using an existing Chromium binary. Optionally set
PREVIEW_DIR to also export screenshots.
"""
import functools
import json
import os
import pathlib
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

from playwright.sync_api import expect, sync_playwright

ROOT = pathlib.Path(__file__).resolve().parents[1]
LIST = [
    ("1", "ana_exemplo", "Boa noite! Hoje vai ter gameplay até mais tarde?"),
    ("2", "leo_exemplo", "Cheguei agora. Qual é o jogo de hoje?"),
    ("3", "nina_exemplo", "O áudio está ótimo por aqui."),
    ("4", "cafe_exemplo", "Tô torcendo pela próxima partida ☕"),
    ("5", "gui_exemplo", "Valeu pela dica da configuração!"),
    ("2", "leo_exemplo", "Agora vi o nome do jogo. Obrigado!"),
]
BASE = dict(
    page=0, role=0, account="Desconectado", connected=False, channel="", own=False,
    code="—", busy=False, pending=False, status="Conecte sua conta Twitch para começar.",
    active=False, chatState="Offline", manual=False, domains="", repeat=True, review=False,
    reviewId="", reviewCount=0, reviewText="Nenhuma revisão pendente", activity="",
    people=[], chat=[], channels=[], channelStatus="", bans=[], bansStatus="",
    selected="", selectedName="", message="", messageText="", punished=False,
    protected=False, resolved="", demo=False, intent=None,
)

def run(browser, url, out):
    page = browser.new_page(viewport={"width": 1280, "height": 800})
    js_errors = []
    page.on("pageerror", lambda error: js_errors.append(str(error)))
    page.on("console", lambda msg: print("console:",msg.type,msg.text) if msg.type == "error" else None)
    page.on("pageerror", lambda error: print("page error:",str(error)))
    page.add_init_script("""
    window.sent = [];
    window.ipc = {postMessage: msg => window.sent.push(JSON.parse(msg))};
    """)
    page.goto(url)
    active = {**BASE}

    def render(**data):
        active.update(data)
        page.evaluate("s => window.guardianState(s)", active)

    def sent(op, **data):
        assert page.evaluate("window.sent.at(-1)") == {"op":op, **data}

    def screenshot(name):
        if out:
            page.screenshot(path=str(out / (name+".jpg")),type="jpeg",quality=91)

    render()
    sent("ready")
    expect(page.get_by_role("button")).to_have_count(2)
    screenshot("Guardian-Mod-Web-Inicio")
    page.get_by_role("button",name="Meu canal (Streamer)").click()
    sent("entry",role=1)
    render(page=1,role=1)
    expect(page.get_by_role("heading",name="Conexão Twitch")).to_be_visible()
    page.get_by_role("textbox",name="Client ID público da Twitch").fill("id_ficticio")
    render(status="Mudança de estado")
    expect(page.locator("#client")).to_have_value("id_ficticio")
    page.get_by_role("button",name="Conectar Twitch").click()
    sent("login",client="id_ficticio",packs=0)
    render(busy=True,code="FAKE-CODE")
    expect(page.get_by_text("FAKE-CODE")).to_be_visible()
    page.get_by_role("button",name="Abrir Twitch").click()
    sent("activate")
    render(page=0,busy=False,code="—")
    page.get_by_role("button",name="Moderação",exact=True).click()
    sent("entry",role=2)
    render(page=1,role=2)
    page.get_by_role("button",name="Experimentar sem login").click()
    sent("navigate",page=2)
    render(page=2)
    page.get_by_role("button",name="Experimentar painel").click()
    sent("demo")
    render(
        people=[{"id":id,"name":name} for id,name,_ in LIST[:5]],
        chat=[{"id":f"demo-msg-{i}","user":id,"name":name,"body":body}
              for i,(id,name,body) in reversed(list(enumerate(LIST)))],
        demo=True,status="Demonstração ativa. Nenhuma ação real é enviada.",
    )
    page.get_by_role("button",name="O áudio está ótimo",exact=False).click()
    sent("select_message",id="demo-msg-2")
    render(selected="3",selectedName="nina_exemplo",message="demo-msg-2",messageText=LIST[2][2])
    expect(page.get_by_role("button",name="Excluir mensagem")).to_be_enabled()
    screenshot("Guardian-Mod-Web-Painel")
    page.get_by_role("button",name="Banir usuário").click()
    sent("stage",kind="panel",code=3,id="")
    render(intent={"ticket":1,"target":"@nina_exemplo","channel":"canal_exemplo","label":"Banir"})
    expect(page.get_by_role("dialog")).to_be_visible()
    expect(page.get_by_role("dialog")).to_contain_text("@canal_exemplo")
    expect(page.get_by_role("dialog")).to_contain_text("@nina_exemplo")
    page.get_by_role("button",name="Confirmar ação").click()
    sent("confirm",ticket=1)
    render(intent=None)
    for width in (820, 430):
        page.set_viewport_size({"width":width,"height":790})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), width
        expect(page.get_by_role("heading",name="Chat ao vivo")).to_be_visible()
    if out:
        screenshot("Guardian-Mod-Web-Compacto")
    render(chat=[{"id":"raw","user":"5","name":"gui_exemplo","body":"<strong>texto literal</strong>"}])
    expect(page.get_by_text("<strong>texto literal</strong>",exact=True)).to_be_visible()
    fixture=os.environ.get("GUARDIAN_CATALOG_FIXTURE")
    if fixture:
        registry=json.loads(pathlib.Path(fixture).read_text())
        commands=dict(items=registry,scopes=[],selection="",held=[],result=None,intent=None,demo=False)
        page.set_viewport_size({"width":1280,"height":800})
        page.get_by_role("button",name="Comandos",exact=True).click()
        sent("navigate",page=7)
        render(page=7,commands=commands)
        expect(page.get_by_role("heading",name="Comandos",exact=True)).to_be_visible()
        expect(page.get_by_role("textbox")).to_have_count(0)
        expect(page.get_by_role("button",name="Shoutout",exact=True)).to_be_visible()
        page.get_by_role("button",name="Shoutout",exact=True).click()
        expect(page.get_by_role("textbox")).to_have_count(1)
        expect(page.get_by_placeholder("@nickname")).to_be_focused()
        expect(page.get_by_role("button",name="Revisar ação")).to_be_disabled()
        page.get_by_role("button",name="Simular comandos").click()
        sent("cmd_demo",enabled=True)
        render(commands={**commands,"demo":True})
        page.get_by_placeholder("@nickname").fill("canal_exemplo")
        page.get_by_role("button",name="Revisar ação").click()
        sent("cmd_stage",command="shoutout",input={"target":"canal_exemplo"})
        render(commands={**commands,"demo":True,"intent":{"ticket":77,"target":"Destino: @canal_exemplo","label":"Dar shoutout","channel":"meu_canal_exemplo","demo":True}})
        expect(page.get_by_role("dialog")).to_contain_text("@canal_exemplo")
        expect(page.get_by_role("dialog")).to_contain_text("@meu_canal_exemplo")
        page.get_by_role("button",name="Confirmar simulação").click()
        sent("cmd_commit",ticket=77)
        render(commands={**commands,"demo":True,"result":{"message":"Simulação. Nada foi enviado à Twitch.","data":None}})
        screenshot("Guardian-Mod-0.7.1-Comandos")
        page.get_by_role("button",name="Avisar",exact=True).click()
        expect(page.get_by_role("textbox")).to_have_count(2)
        expect(page.get_by_placeholder("@nickname")).to_have_value("")
        page.get_by_role("button",name="Modo Escudo",exact=True).click()
        expect(page.get_by_role("textbox")).to_have_count(0)
        page.get_by_role("button",name="Somente na Twitch",exact=True).click()
        expect(page.get_by_role("textbox")).to_have_count(0)
        page.get_by_role("button",name="Presentear inscrição",exact=True).click()
        expect(page.get_by_role("button",name="Abrir Twitch")).to_be_visible()
        expect(page.get_by_role("button",name="Revisar ação")).to_have_count(0)
        for width in (820,430):
            page.set_viewport_size({"width":width,"height":790})
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        print(f"OK: Central com {len(registry)} itens; campos de Shoutout, Avisar e Modo Escudo; confirmação e fallback.")
    assert not js_errors, js_errors
    print("OK: duas entradas, código visível, demonstração, confirmação, texto literal e layouts 1280/820/430 px")

if __name__ == "__main__":
    server=ThreadingHTTPServer(("127.0.0.1",0),functools.partial(SimpleHTTPRequestHandler,directory=ROOT/"web"))
    threading.Thread(target=server.serve_forever,daemon=True).start()
    dest=os.environ.get("PREVIEW_DIR")
    with sync_playwright() as p:
        browser=p.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH") or None)
        run(browser,f"http://127.0.0.1:{server.server_port}/",pathlib.Path(dest) if dest else None)
        browser.close()
    server.shutdown()
