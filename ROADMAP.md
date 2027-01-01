# Roadmap — IBKR TWS Advanced Charts coverage

**Goal:** every *study/indicator* Interactive Brokers Trader Workstation exposes in **Advanced Charts** (`fx` / Studies) should have a `finance-solution` math equivalent (batch + `*State` where a live window exists).

TWS Advanced Charts are TradingView-powered; the classic TWS **Chart Indicators** list (and later “slew of new indicators” notes) is the inventory. Drawing tools, volume profile *visible range*, and session-calendar studies stay out of this crate (you own bars and viewports).

Status vs `0.6.0`:

| TWS / Advanced Charts study | Status |
|-----------------------------|--------|
| SMA / EMA / WMA / HMA / DEMA / TEMA / KAMA (AMA) | **done** |
| Bollinger Bands | **done** |
| Bollinger Band Width | **done** (0.6.0) |
| Keltner Channel | **done** |
| Donchian | **done** |
| Envelope (MA ± %) | **done** (0.6.0) |
| MACD | **done** |
| RSI | **done** |
| Stochastic (fast/full/slow) | **done** (params packs) |
| Stochastic RSI | **done** (0.6.0) |
| Williams %R | **done** |
| CCI | **done** |
| Momentum / ROC | **done** |
| MFI | **done** |
| OBV | **done** |
| ATR / NATR / True Range | **done** |
| ADX / DMI | **done** |
| Parabolic SAR | **done** |
| Supertrend | **done** |
| VWAP / RVOL | **done** |
| Linear Regression | **done** |
| GMMA | **done** (0.6.0) |
| Ichimoku Cloud | **done** (0.6.0) |
| Zig Zag | **done** (0.6.0) |
| Accumulation/Distribution | **done** (0.6.0) |
| Chaikin Money Flow | **done** (0.6.0) |
| Chaikin Oscillator | **done** (0.6.0) |
| Accelerator/Decelerator | **done** (0.6.0) |
| Accumulation Swing Index | **done** (0.6.0) |
| Chande Momentum Oscillator | **done** (0.6.0) |
| Connors RSI | **done** (0.6.0) |
| Coppock Curve | **done** (0.6.0) |
| Detrended Price Oscillator | **done** (0.6.0) |
| Elder-Ray | **done** (0.6.0) |
| Force Index | **done** (0.6.0) |
| Intraday Intensity / % | **done** (0.6.0) |
| Percentage Price Oscillator (PPO) | **done** (0.6.0) |
| Price Oscillator (APO) | **done** (0.6.0) |
| Relative Momentum Index | **done** (0.6.0) |
| True Strength Index | **done** (0.6.0) |
| Know Sure Thing | **done** (0.6.0) |
| McGinley Dynamic | **done** (0.6.0) |
| Arnaud Legoux MA (ALMA) | **done** (0.6.0) |
| Ease of Movement | **done** (0.6.0) |
| MA Crossover helper | **done** (0.6.0) |
| Pivot Points | **done** (0.6.0) |
| Chop Zone / Choppiness Index | **done** (0.6.0) |
| 52-week High/Low | **done** (0.6.0) |
| Volume Profile Fixed / Visible Range | **out of scope** (needs price-volume bins + viewport) |
| Correlation Coefficient | **done** (0.6.0; rolling `rolling_correlation` + path `stocks::risk::correlation`) |

Sources: [TWS Chart Indicators](https://www.ibkrguides.com/traderworkstation/chart-indicators.htm), [Advanced Chart](https://www.ibkrguides.com/traderworkstation/advanced-chart.htm), IBKR 10.41 release notes.

Implementation waves (0.6.0):

1. **Wave Ichimoku + A/D family** — Ichimoku, Acc/Dist, CMF, Chaikin Osc, Force Index — **done**
2. **Wave oscillators** — StochRSI, TSI, CMO, PPO/APO, RMI, Connors RSI — **done**
3. **Wave averages** — ALMA, McGinley, envelopes, BB width, MA crossover — **done**
4. **Wave cycle / trend** — Coppock, DPO, ZigZag, Elder-Ray, KST, Choppiness — **done**
5. **Wave remaining** — AC/AO, ASI, Intraday Intensity/%, EOM, Pivots, 52-week High/Low, rolling correlation — **done**  

Each new study follows the existing TA layers: `*Params` → `Validated*` → batch + `*State` → optional `*_solution` table.
