// Float-heavy page: trig, powers, rotation, gradients, curves.
#set document(title: "Float stress")
#set page(paper: "a4", margin: 1cm)
#set text(font: "Host Grotesk", size: 9pt)
#for i in range(1, 80) {
  place(dx: 250pt + calc.cos(i * 7.3deg) * 200pt, dy: 380pt + calc.sin(i * 7.3deg) * 300pt,
    rotate(i * 13.7deg, scale(x: 100% + calc.ln(i) * 3%, reflow: false)[T#calc.round(calc.pow(1.01, i) * calc.exp(0.013 * i) * calc.sqrt(i), digits: 9)]))
}
#place(dy: 20pt, circle(radius: 33.3pt, fill: gradient.radial(red, blue)))
#place(dy: 100pt, ellipse(width: 90.1pt, height: 41.7pt, fill: gradient.conic(red, green, blue)))
#place(dy: 160pt, rect(width: 111pt, height: 44pt, radius: 7pt, fill: gradient.linear(red, yellow, angle: 37deg, space: oklab)))
#place(dy: 220pt, curve(curve.move((0pt, 0pt)), curve.cubic((31pt, 57pt), (77pt, -23pt), (120pt, 31pt))))
#place(dy: 280pt, image(bytes("<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'><g transform='rotate(27 50 50) skewX(11)'><circle cx='50' cy='50' r='31' fill='teal'/><path d='M10 80 A 40 25 33 0 1 90 70' stroke='black' fill='none'/></g><text x='10' y='20' font-family='Host Grotesk' font-size='12'>svg text</text></svg>"), format: "svg", width: 120pt))
