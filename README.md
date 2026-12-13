# Explorador 3D — Rust + WebAssembly

Mundo 3D explorável (raycasting), missões, 7 gemas escondidas, NPCs com diálogos,
pontuação e controles para PC e celular. A interface (HUD, missões, diálogos) é
construída pelo próprio Rust via `web-sys`; o `index.html` é só a casca.

## Rodar

```bash
cargo install wasm-pack            # uma vez
wasm-pack build --target web --release
python3 -m http.server 8080        # ou qualquer servidor estático
```
Abra http://localhost:8080. Para testar no celular na mesma rede, use o IP do PC
(ex.: http://192.168.0.10:8080). Para jogar no celular fora da rede local, publique
a pasta em um host com HTTPS.

## Controles
- PC: WASD/setas andam e giram · arrastar o mouse para olhar · E interagir
- Celular: joystick na metade esquerda · arrastar na metade direita para olhar · botão AÇÃO

## Objetivos
1. Colete 3 gemas
2. Fale com o Ancião
3. Fale com a Viajante
4. Chegue à saída (canto sudeste), depois de cumprir as anteriores
