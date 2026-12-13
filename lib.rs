use std::cell::RefCell;
use std::collections::HashSet;
use std::f64::consts::TAU;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, Document, Event, EventTarget, HtmlCanvasElement, HtmlElement,
    KeyboardEvent, MouseEvent, TouchEvent, Window,
};

const FOV: f64 = 0.66;
const MOVE_SPEED: f64 = 3.0;
const TURN_SPEED: f64 = 2.2;
const GEMS_GOAL: u32 = 3;

// '#' parede · '.' chão · 'P' início · 'E' saída
const MAP: [&str; 16] = [
    "################",
    "#..............#",
    "#..##....#.....#",
    "#..#.....#.....#",
    "#..#.........#.#",
    "#....###.......#",
    "#.P....#...##..#",
    "#......#.......#",
    "####.####......#",
    "#..........#...#",
    "#.N...#.....#..#",
    "#.....#.....#..#",
    "#.......#......#",
    "#...##.....#...#",
    "#.........#...E#",
    "################",
];

#[derive(Default)]
struct Input {
    keys: HashSet<String>,
    look: f64,
    stick: (f64, f64),
    stick_id: Option<i32>,
    stick_origin: (f64, f64),
    stick_pos: (f64, f64),
    look_id: Option<i32>,
    look_x: f64,
    mouse_down: bool,
    mouse_x: f64,
}

struct Npc {
    x: f64,
    y: f64,
    name: &'static str,
    lines: &'static [&'static str],
    talked: bool,
}

struct Item {
    x: f64,
    y: f64,
    taken: bool,
}

struct Mission {
    title: &'static str,
    reward: u32,
    done: bool,
}

struct Game {
    x: f64,
    y: f64,
    angle: f64,
    time: f64,
    npcs: Vec<Npc>,
    items: Vec<Item>,
    missions: Vec<Mission>,
    score: u32,
    gems: u32,
    dialog: Option<(usize, usize)>,
    toast: String,
    toast_t: f64,
    won: bool,
    input: Input,
}

fn dist(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt()
}

fn is_wall(x: f64, y: f64) -> bool {
    if x < 0.0 || y < 0.0 {
        return true;
    }
    MAP.get(y as usize)
        .and_then(|row| row.as_bytes().get(x as usize))
        .map_or(true, |&c| c == b'#')
}

impl Game {
    fn new() -> Self {
        let item_spots = [
            (5.5, 1.5), (13.5, 1.5), (10.5, 5.5), (6.5, 9.5),
            (13.5, 11.5), (9.5, 13.5), (4.5, 8.5), // a última está escondida numa fresta
        ];
        Game {
            x: 2.5,
            y: 6.5,
            angle: 0.0,
            time: 0.0,
            npcs: vec![
                Npc {
                    x: 2.5,
                    y: 10.5,
                    name: "Ancião",
                    talked: false,
                    lines: &[
                        "Viajante, este lugar esconde 7 gemas. Algumas estão à vista; outras, atrás de passagens secretas.",
                        "Colete pelo menos 3 para ganhar forças. Depois, siga para leste, onde a Viajante aguarda.",
                    ],
                },
                Npc {
                    x: 12.5,
                    y: 7.5,
                    name: "Viajante",
                    talked: false,
                    lines: &[
                        "Você chegou! A saída fica no canto sudeste, mas só se abre para quem cumpriu as missões.",
                        "Boa sorte, explorador. Cuidado com as paredes!",
                    ],
                },
            ],
            items: item_spots.iter().map(|&(x, y)| Item { x, y, taken: false }).collect(),
            missions: vec![
                Mission { title: "Colete 3 gemas", reward: 100, done: false },
                Mission { title: "Fale com o Ancião", reward: 50, done: false },
                Mission { title: "Fale com a Viajante", reward: 50, done: false },
                Mission { title: "Chegue à saída", reward: 200, done: false },
            ],
            score: 0,
            gems: 0,
            dialog: None,
            toast: String::new(),
            toast_t: 0.0,
            won: false,
            input: Input::default(),
        }
    }

    fn say(&mut self, msg: &str) {
        self.toast = msg.to_string();
        self.toast_t = 2.5;
    }

    fn move_by(&mut self, dx: f64, dy: f64) {
        const R: f64 = 0.2;
        let (nx, ny) = (self.x + dx, self.y + dy);
        let blocked = [(-R, -R), (R, -R), (-R, R), (R, R)]
            .iter()
            .any(|(ox, oy)| is_wall(nx + ox, ny + oy));
        if !blocked {
            self.x = nx;
            self.y = ny;
        }
    }

    fn interact(&mut self) {
        if let Some((n, l)) = self.dialog {
            if l + 1 < self.npcs[n].lines.len() {
                self.dialog = Some((n, l + 1));
            } else {
                self.npcs[n].talked = true;
                self.dialog = None;
            }
            return;
        }
        match self.npcs.iter().position(|n| dist(self.x, self.y, n.x, n.y) < 1.8) {
            Some(i) => self.dialog = Some((i, 0)),
            None => self.say("Nada por perto. Procure um NPC ou uma gema."),
        }
    }

    fn update(&mut self, dt: f64) {
        self.time += dt;
        self.toast_t = (self.toast_t - dt).max(0.0);

        if self.dialog.is_none() && !self.won {
            let (mut fwd, mut side, mut turn) =
                (self.input.stick.1, self.input.stick.0, self.input.look);
            self.input.look = 0.0;
            {
                let k = &self.input.keys;
                if k.contains("w") || k.contains("arrowup") { fwd += 1.0; }
                if k.contains("s") || k.contains("arrowdown") { fwd -= 1.0; }
                if k.contains("d") { side += 1.0; }
                if k.contains("a") { side -= 1.0; }
                if k.contains("arrowleft") { turn -= TURN_SPEED * dt; }
                if k.contains("arrowright") { turn += TURN_SPEED * dt; }
            }
            fwd = fwd.clamp(-1.0, 1.0);
            side = side.clamp(-1.0, 1.0);
            self.angle += turn;
            let (dx, dy) = (self.angle.cos(), self.angle.sin());
            let mx = (dx * fwd - dy * side) * MOVE_SPEED * dt;
            let my = (dy * fwd + dx * side) * MOVE_SPEED * dt;
            self.move_by(mx, 0.0);
            self.move_by(0.0, my);
        }

        // Coleta automática ao passar perto
        let picked: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| !it.taken && dist(self.x, self.y, it.x, it.y) < 0.6)
            .map(|(i, _)| i)
            .collect();
        for i in picked {
            self.items[i].taken = true;
            self.gems += 1;
            self.score += 50;
            self.say("💎 Gema coletada! +50");
        }

        // Progresso das missões
        let at_exit = dist(self.x, self.y, 14.5, 14.5) < 0.9;
        let others_done = self.missions[..3].iter().all(|m| m.done);
        let conds = [
            self.gems >= GEMS_GOAL,
            self.npcs[0].talked,
            self.npcs[1].talked,
            at_exit && others_done,
        ];
        for (i, ok) in conds.iter().enumerate() {
            if *ok && !self.missions[i].done {
                self.missions[i].done = true;
                self.score += self.missions[i].reward;
                let msg = format!(
                    "✔ Missão concluída: {} (+{})",
                    self.missions[i].title, self.missions[i].reward
                );
                self.say(&msg);
            }
        }
        if at_exit && !others_done && !self.won {
            self.say("A saída ainda está trancada: cumpra as missões anteriores.");
        }
        if !self.won && self.missions.iter().all(|m| m.done) {
            self.won = true;
            let msg = format!("🏆 Você venceu! Pontuação final: {}", self.score);
            self.say(&msg);
            self.toast_t = 1e9;
        }
    }
}

// Lança um raio pelo DDA e devolve (distância perpendicular, lado atingido, tom da parede)
fn cast(px: f64, py: f64, rdx: f64, rdy: f64) -> (f64, bool, u8) {
    let mut mx = px.floor() as i32;
    let mut my = py.floor() as i32;
    let ddx = if rdx == 0.0 { 1e30 } else { (1.0 / rdx).abs() };
    let ddy = if rdy == 0.0 { 1e30 } else { (1.0 / rdy).abs() };
    let (sx, mut sdx) = if rdx < 0.0 {
        (-1, (px - mx as f64) * ddx)
    } else {
        (1, (mx as f64 + 1.0 - px) * ddx)
    };
    let (sy, mut sdy) = if rdy < 0.0 {
        (-1, (py - my as f64) * ddy)
    } else {
        (1, (my as f64 + 1.0 - py) * ddy)
    };
    let mut side = false;
    loop {
        if sdx < sdy {
            sdx += ddx;
            mx += sx;
            side = false;
        } else {
            sdy += ddy;
            my += sy;
            side = true;
        }
        if is_wall(mx as f64 + 0.5, my as f64 + 0.5) {
            break;
        }
    }
    let perp = if !side { sdx - ddx } else { sdy - ddy };
    (perp.max(0.01), side, ((mx + my) & 1) as u8)
}

fn fill(c: &CanvasRenderingContext2d, s: &str) {
    c.set_fill_style(&JsValue::from_str(s));
}

fn draw_npc(c: &CanvasRenderingContext2d, n: &Npc, sx: f64, h: f64, size: f64) {
    let top = h / 2.0 - size * 0.5;
    let bottom = h / 2.0 + size * 0.5;
    fill(c, "#4a3a5e");
    c.fill_rect(sx - size * 0.2, top + size * 0.35, size * 0.4, bottom - (top + size * 0.35));
    fill(c, "#e9c9a2");
    c.begin_path();
    let _ = c.arc(sx, top + size * 0.25, size * 0.13, 0.0, TAU);
    c.fill();
    fill(c, "#efe6d2");
    c.set_font(&format!("bold {}px Georgia, serif", (size * 0.12).clamp(10.0, 28.0)));
    c.set_text_align("center");
    let _ = c.fill_text(n.name, sx, top - 6.0);
    if !n.talked {
        fill(c, "#e8b64c");
        c.set_font(&format!("bold {}px sans-serif", (size * 0.2).clamp(14.0, 40.0)));
        let _ = c.fill_text("!", sx, top - 30.0);
    }
}

fn draw_gem(c: &CanvasRenderingContext2d, sx: f64, h: f64, size: f64, t: f64) {
    let r = size * 0.12;
    let cy = h / 2.0 + size * 0.15 + (t * 3.0 + sx * 0.01).sin() * r * 0.4;
    c.begin_path();
    c.move_to(sx, cy - r * 1.4);
    c.line_to(sx + r, cy);
    c.line_to(sx, cy + r * 1.4);
    c.line_to(sx - r, cy);
    c.close_path();
    fill(c, "#e8b64c");
    c.fill();
    c.set_stroke_style(&JsValue::from_str("#fff6d8"));
    c.stroke();
}

struct Hud {
    score: HtmlElement,
    missions: HtmlElement,
    toast: HtmlElement,
    dialog: HtmlElement,
}

struct App {
    g: Game,
    ctx: CanvasRenderingContext2d,
    canvas: HtmlCanvasElement,
    win: Window,
    hud: Hud,
    cache: [String; 4],
}

fn put(el: &HtmlElement, last: &mut String, text: String) {
    if *last != text {
        el.set_inner_html(&text);
        *last = text;
    }
}

impl App {
    fn hud_update(&mut self) {
        let g = &self.g;
        let score = format!("⭐ {} pontos<br>💎 {}/{} gemas", g.score, g.gems, g.items.len());
        let done = g.missions.iter().filter(|m| m.done).count();
        let mut missions = format!("<b>Missões ({}/{})</b><br>", done, g.missions.len());
        for m in &g.missions {
            missions += &format!("{} {}<br>", if m.done { "✅" } else { "⬜" }, m.title);
        }
        let dialog = match g.dialog {
            Some((n, l)) => {
                let npc = &g.npcs[n];
                format!(
                    "<b style=\"color:#e8b64c\">{}</b><br><br>{}<br><br><small style=\"opacity:.6\">toque ou E para continuar</small>",
                    npc.name, npc.lines[l]
                )
            }
            None => String::new(),
        };
        let _ = self.hud.toast.style().set_property(
            "opacity",
            if g.toast_t > 0.0 { "1" } else { "0" },
        );
        let _ = self.hud.dialog.style().set_property(
            "display",
            if g.dialog.is_some() { "block" } else { "none" },
        );
        let toast = if g.toast_t > 0.0 { g.toast.clone() } else { String::new() };
        put(&self.hud.score, &mut self.cache[0], score);
        put(&self.hud.missions, &mut self.cache[1], missions);
        put(&self.hud.dialog, &mut self.cache[2], dialog);
        put(&self.hud.toast, &mut self.cache[3], toast);
    }

    fn draw(&self) {
        let c = &self.ctx;
        let w = self.canvas.width() as f64;
        let h = self.canvas.height() as f64;
        let g = &self.g;
        let (dx, dy) = (g.angle.cos(), g.angle.sin());
        let (plx, ply) = (-dy * FOV, dx * FOV);

        // Céu e chão
        fill(c, "#0f1a18");
        c.fill_rect(0.0, 0.0, w, h / 2.0);
        fill(c, "#2a2620");
        c.fill_rect(0.0, h / 2.0, w, h / 2.0);

        // Paredes
        let cols = (w as usize / 2).max(1);
        let mut zbuf = vec![0.0f64; cols];
        for i in 0..cols {
            let x = i as f64 * 2.0;
            let cam = 2.0 * x / w - 1.0;
            let (perp, side, tone) = cast(g.x, g.y, dx + plx * cam, dy + ply * cam);
            let lh = (h / perp).min(h * 4.0);
            let top = (h - lh) / 2.0;
            let base = if tone == 0 { (150.0, 118.0, 84.0) } else { (92.0, 128.0, 118.0) };
            let mut k = 1.0 / (1.0 + perp * 0.2);
            if side {
                k *= 0.7;
            }
            fill(
                c,
                &format!("rgb({},{},{})", (base.0 * k) as u8, (base.1 * k) as u8, (base.2 * k) as u8),
            );
            c.fill_rect(x, top, 2.0, lh);
            zbuf[i] = perp;
        }

        // Sprites (NPCs e gemas), do mais distante para o mais próximo
        let inv = 1.0 / (plx * dy - dx * ply);
        let project = |ex: f64, ey: f64| {
            let (sx, sy) = (ex - g.x, ey - g.y);
            (inv * (dy * sx - dx * sy), inv * (-ply * sx + plx * sy))
        };
        let mut list: Vec<(f64, bool, usize)> = Vec::new();
        for (i, n) in g.npcs.iter().enumerate() {
            list.push((project(n.x, n.y).1, true, i));
        }
        for (i, it) in g.items.iter().enumerate() {
            if !it.taken {
                list.push((project(it.x, it.y).1, false, i));
            }
        }
        list.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        for (ty, is_npc, i) in list {
            if ty < 0.2 {
                continue;
            }
            let (tx, _) = if is_npc {
                project(g.npcs[i].x, g.npcs[i].y)
            } else {
                project(g.items[i].x, g.items[i].y)
            };
            let sx = (w / 2.0) * (1.0 + tx / ty);
            let zi = ((sx.max(0.0) as usize) / 2).min(cols - 1);
            if ty > zbuf[zi] {
                continue; // atrás de uma parede
            }
            let size = h / ty;
            if is_npc {
                draw_npc(c, &g.npcs[i], sx, h, size);
            } else {
                draw_gem(c, sx, h, size, g.time);
            }
        }

        // Joystick virtual (celular)
        let inp = &g.input;
        if inp.stick_id.is_some() {
            let (ox, oy) = inp.stick_origin;
            let (kx, ky) = inp.stick_pos;
            fill(c, "rgba(239,230,210,.15)");
            c.begin_path();
            let _ = c.arc(ox, oy, 60.0, 0.0, TAU);
            c.fill();
            fill(c, "rgba(232,182,76,.7)");
            c.begin_path();
            let _ = c.arc(kx, ky, 26.0, 0.0, TAU);
            c.fill();
        }
    }
}

fn panel(doc: &Document, parent: &HtmlElement, css: &str) -> Result<HtmlElement, JsValue> {
    let el: HtmlElement = doc.create_element("div")?.dyn_into()?;
    el.set_attribute("style", &format!("position:fixed;{css}"))?;
    parent.append_child(&el)?;
    Ok(el)
}

fn fit(canvas: &HtmlCanvasElement, win: &Window) {
    let w = win.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(800.0);
    let h = win.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(600.0);
    canvas.set_width(w as u32);
    canvas.set_height(h as u32);
}

macro_rules! on {
    ($target:expr, $name:expr, $ev:ty, $f:expr) => {{
        let cb = Closure::wrap(Box::new($f) as Box<dyn FnMut($ev)>);
        $target.add_event_listener_with_callback($name, cb.as_ref().unchecked_ref())?;
        cb.forget();
    }};
}

#[wasm_bindgen(start)]
pub fn main() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("sem janela")?;
    let document = window.document().ok_or("sem documento")?;
    let body = document.body().ok_or("sem body")?;
    body.set_attribute(
        "style",
        "margin:0;overflow:hidden;background:#000;font-family:system-ui,sans-serif;user-select:none;touch-action:none;color:#efe6d2",
    )?;

    let canvas: HtmlCanvasElement = document.create_element("canvas")?.dyn_into()?;
    canvas.set_attribute("style", "position:fixed;inset:0;display:block")?;
    body.append_child(&canvas)?;
    fit(&canvas, &window);
    let ctx: CanvasRenderingContext2d =
        canvas.get_context("2d")?.ok_or("sem contexto 2d")?.dyn_into()?;

    const BOX: &str = "color:#efe6d2;background:rgba(15,26,24,.72);padding:10px 14px;border-radius:10px;border:1px solid rgba(232,182,76,.35);";
    let hud = Hud {
        score: panel(&document, &body, &format!("top:12px;left:12px;font-size:15px;line-height:1.5;{BOX}"))?,
        missions: panel(&document, &body, &format!("top:12px;right:12px;max-width:46vw;font-size:14px;line-height:1.6;{BOX}"))?,
        toast: panel(&document, &body, "top:38%;left:50%;transform:translate(-50%,-50%);width:90vw;text-align:center;color:#e8b64c;font-family:Georgia,serif;font-size:20px;text-shadow:0 2px 8px #000;opacity:0;transition:opacity .3s;pointer-events:none")?,
        dialog: panel(&document, &body, &format!("bottom:24px;left:50%;transform:translateX(-50%);width:min(680px,92vw);font-size:16px;line-height:1.5;cursor:pointer;display:none;background:rgba(15,26,24,.94);color:#efe6d2;border:2px solid #e8b64c;border-radius:14px;padding:16px 18px"))?,
    };
    let btn = panel(&document, &body, "bottom:28px;right:24px;width:86px;height:86px;border-radius:50%;background:rgba(232,182,76,.3);border:2px solid #e8b64c;color:#efe6d2;font-weight:bold;display:flex;align-items:center;justify-content:center;cursor:pointer")?;
    btn.set_inner_html("AÇÃO");
    let hint = panel(&document, &body, "bottom:24px;left:12px;max-width:50vw;font-size:12px;opacity:.8;padding:6px 10px;border-radius:8px;background:rgba(0,0,0,.4)")?;
    hint.set_inner_html("PC: WASD/setas andam · arraste o mouse para olhar · E interage<br>Celular: joystick à esquerda · arraste à direita para olhar · botão AÇÃO");

    let btn_t: EventTarget = btn.clone().into();
    let dialog_t: EventTarget = hud.dialog.clone().into();
    let ct: EventTarget = canvas.clone().into();
    let wt: EventTarget = window.clone().into();

    let app = Rc::new(RefCell::new(App {
        g: Game::new(),
        ctx,
        canvas: canvas.clone(),
        win: window.clone(),
        hud,
        cache: Default::default(),
    }));

    // Teclado
    {
        let a = app.clone();
        on!(wt, "keydown", KeyboardEvent, move |e: KeyboardEvent| {
            let k = e.key().to_lowercase();
            if k.starts_with("arrow") || k == " " {
                e.prevent_default();
            }
            if (k == "e" || k == " ") && !e.repeat() {
                a.borrow_mut().g.interact();
            }
            a.borrow_mut().g.input.keys.insert(k);
        });
    }
    {
        let a = app.clone();
        on!(wt, "keyup", KeyboardEvent, move |e: KeyboardEvent| {
            a.borrow_mut().g.input.keys.remove(&e.key().to_lowercase());
        });
    }

    // Mouse: arrastar para olhar
    {
        let a = app.clone();
        on!(ct, "mousedown", MouseEvent, move |e: MouseEvent| {
            let mut ap = a.borrow_mut();
            ap.g.input.mouse_down = true;
            ap.g.input.mouse_x = e.client_x() as f64;
        });
    }
    {
        let a = app.clone();
        on!(wt, "mousemove", MouseEvent, move |e: MouseEvent| {
            let mut ap = a.borrow_mut();
            if ap.g.input.mouse_down {
                let x = e.client_x() as f64;
                let inp = &mut ap.g.input;
                inp.look += (x - inp.mouse_x) * 0.005;
                inp.mouse_x = x;
            }
        });
    }
    {
        let a = app.clone();
        on!(wt, "mouseup", MouseEvent, move |_e: MouseEvent| {
            a.borrow_mut().g.input.mouse_down = false;
        });
    }

    // Toque: joystick na metade esquerda, olhar na direita
    {
        let a = app.clone();
        on!(ct, "touchstart", TouchEvent, move |e: TouchEvent| {
            e.prevent_default();
            let mut ap = a.borrow_mut();
            let w = ap.canvas.width() as f64;
            let list = e.changed_touches();
            for i in 0..list.length() {
                if let Some(t) = list.get(i) {
                    let (x, y) = (t.client_x() as f64, t.client_y() as f64);
                    let id = t.identifier();
                    let inp = &mut ap.g.input;
                    if x < w * 0.45 && inp.stick_id.is_none() {
                        inp.stick_id = Some(id);
                        inp.stick_origin = (x, y);
                        inp.stick_pos = (x, y);
                    } else if inp.look_id.is_none() {
                        inp.look_id = Some(id);
                        inp.look_x = x;
                    }
                }
            }
        });
    }
    {
        let a = app.clone();
        on!(ct, "touchmove", TouchEvent, move |e: TouchEvent| {
            e.prevent_default();
            let mut ap = a.borrow_mut();
            let list = e.changed_touches();
            for i in 0..list.length() {
                if let Some(t) = list.get(i) {
                    let (x, y) = (t.client_x() as f64, t.client_y() as f64);
                    let id = Some(t.identifier());
                    let inp = &mut ap.g.input;
                    if id == inp.stick_id {
                        let (ox, oy) = inp.stick_origin;
                        let (dx, dy) = (x - ox, y - oy);
                        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                        let k = (60.0 / len).min(1.0);
                        inp.stick_pos = (ox + dx * k, oy + dy * k);
                        inp.stick = (dx * k / 60.0, -(dy * k / 60.0));
                    } else if id == inp.look_id {
                        inp.look += (x - inp.look_x) * 0.006;
                        inp.look_x = x;
                    }
                }
            }
        });
    }
    {
        let a = app.clone();
        on!(ct, "touchend", TouchEvent, move |e: TouchEvent| {
            let mut ap = a.borrow_mut();
            let list = e.changed_touches();
            for i in 0..list.length() {
                if let Some(t) = list.get(i) {
                    let id = Some(t.identifier());
                    let inp = &mut ap.g.input;
                    if id == inp.stick_id {
                        inp.stick_id = None;
                        inp.stick = (0.0, 0.0);
                    }
                    if id == inp.look_id {
                        inp.look_id = None;
                    }
                }
            }
        });
    }

    // Botão AÇÃO e caixa de diálogo
    {
        let a = app.clone();
        on!(btn_t, "click", Event, move |_e: Event| {
            a.borrow_mut().g.interact();
        });
    }
    {
        let a = app.clone();
        on!(dialog_t, "click", Event, move |_e: Event| {
            a.borrow_mut().g.interact();
        });
    }

    // Redimensionar
    {
        let c2 = canvas.clone();
        let w2 = window.clone();
        on!(wt, "resize", Event, move |_e: Event| fit(&c2, &w2));
    }

    // Laço principal
    let tick: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let tick2 = tick.clone();
    let win2 = window.clone();
    let a = app.clone();
    let mut last = -1.0f64;
    *tick.borrow_mut() = Some(Closure::wrap(Box::new(move |t: f64| {
        let dt = if last < 0.0 { 0.0 } else { ((t - last) / 1000.0).min(0.05) };
        last = t;
        {
            let mut ap = a.borrow_mut();
            ap.g.update(dt);
            ap.hud_update();
            ap.draw();
        }
        if let Some(cb) = tick2.borrow().as_ref() {
            let _ = win2.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }) as Box<dyn FnMut(f64)>));
    if let Some(cb) = tick.borrow().as_ref() {
        window.request_animation_frame(cb.as_ref().unchecked_ref())?;
    }
    Ok(())
}
