//! Muda a velocidade sem mudar o tom (WSOLA). A saída é feita de pedaços de
//! 30 ms que se sobrepõem pela metade; cada um é buscado até 10 ms em volta do
//! lugar que a velocidade manda, onde melhor continua o anterior.

pub struct Stretch {
    speed: f64,
    channels: usize,
    /// Quadros que cada pedaço põe na saída: metade dele.
    hop: usize,
    /// Quadros para cada lado em que um pedaço é buscado.
    reach: usize,
    /// Entrada que ainda será usada; o primeiro quadro é o `first`.
    held: Vec<f32>,
    first: usize,
    /// Onde começou o último pedaço.
    previous: usize,
    pieces: usize,
}

impl Stretch {
    /// `speed` e `channels` são maiores que zero.
    pub fn new(rate: u32, channels: u16, speed: f32) -> Self {
        let millis = |millis: u32| (rate as usize * millis as usize / 1000).max(1);
        Self {
            speed: f64::from(speed),
            channels: usize::from(channels),
            hop: millis(15),
            reach: millis(10),
            held: Vec::new(),
            first: 0,
            previous: 0,
            pieces: 0,
        }
    }

    /// A saída que já dá para fazer com o que chegou, em canais intercalados.
    /// Em 1× são as próprias amostras.
    pub fn push(&mut self, input: Vec<f32>) -> Vec<f32> {
        if self.speed == 1. {
            return input;
        }
        self.held.extend(input);
        let mut out = Vec::new();
        while self.step(&mut out) {}
        out
    }

    /// O fim do som: com o que já saiu, dá a duração dividida pela velocidade.
    pub fn finish(&mut self) -> Vec<f32> {
        if self.speed == 1. {
            return Vec::new();
        }
        let wanted = (self.end() as f64 / self.speed).round() as usize;
        let made = self.pieces * self.hop;
        let mut out = Vec::new();
        while self.pieces * self.hop < wanted {
            if !self.step(&mut out) {
                // Os últimos pedaços são completados com silêncio.
                let silence = self.hop * self.channels;
                self.held.resize(self.held.len() + silence, 0.);
            }
        }
        out.truncate(wanted.saturating_sub(made) * self.channels);
        out
    }

    /// Quadros recebidos.
    fn end(&self) -> usize {
        self.first + self.held.len() / self.channels
    }

    /// Onde a velocidade manda começar o pedaço `piece`.
    fn place(&self, piece: usize) -> usize {
        (piece as f64 * self.hop as f64 * self.speed).round() as usize
    }

    /// Põe o próximo pedaço em `out`; `false` se falta entrada.
    fn step(&mut self, out: &mut Vec<f32>) -> bool {
        let place = self.place(self.pieces);
        if place + self.reach + 2 * self.hop > self.end() {
            return false;
        }
        if self.pieces == 0 {
            out.extend_from_slice(self.frames(0, self.hop));
        } else {
            let start = self.closest(place);
            self.blend(start, out);
            self.previous = start;
        }
        self.pieces += 1;
        self.discard();
        true
    }

    /// Passa do que seguiria o pedaço anterior para o que começa em `start`.
    fn blend(&self, start: usize, out: &mut Vec<f32>) {
        let old = self.frames(self.previous + self.hop, self.hop);
        let new = self.frames(start, self.hop);
        let pairs = old.iter().zip(new).enumerate();
        out.extend(pairs.map(|(i, (old, new))| {
            let at = (i / self.channels) as f32 / self.hop as f32;
            let fade = 0.5 - 0.5 * (std::f32::consts::PI * at).cos();
            old + (new - old) * fade
        }));
    }

    /// O começo, perto de `place`, mais parecido com a continuação do anterior.
    fn closest(&self, place: usize) -> usize {
        let wanted = self.mono(self.previous + self.hop, self.hop);
        let from = place.saturating_sub(self.reach);
        let region = self.mono(from, place + self.reach + self.hop - from);
        let likeness = |candidate: &[f32]| {
            let pairs = candidate.iter().zip(&wanted);
            let (dot, energy) = pairs.fold((0., 0.), |(dot, energy), (c, w)| {
                (dot + c * w, energy + c * c)
            });
            dot / f32::sqrt(energy + 1e-9)
        };
        // Empate (silêncio) fica no lugar pedido.
        let there = region.get(place - from..place - from + self.hop);
        let mut best = (place, there.map_or(f32::MIN, likeness));
        for (offset, candidate) in region.windows(self.hop).enumerate() {
            let score = likeness(candidate);
            if score > best.1 {
                best = (from + offset, score);
            }
        }
        best.0
    }

    /// Os quadros pedidos, todos ainda guardados.
    fn frames(&self, start: usize, len: usize) -> &[f32] {
        let at = (start - self.first) * self.channels;
        let range = at..at + len * self.channels;
        self.held.get(range).unwrap_or_default()
    }

    /// Os quadros pedidos com os canais somados: um só lugar serve a todos.
    fn mono(&self, start: usize, len: usize) -> Vec<f32> {
        let frames = self.frames(start, len).chunks_exact(self.channels);
        frames.map(|frame| frame.iter().sum()).collect()
    }

    /// Solta o que nenhum pedaço por vir vai usar.
    fn discard(&mut self) {
        let next = self.place(self.pieces).saturating_sub(self.reach);
        let keep = next.min(self.previous + self.hop).max(self.first);
        let used = ((keep - self.first) * self.channels).min(self.held.len());
        self.held.drain(..used);
        self.first = keep;
    }
}
