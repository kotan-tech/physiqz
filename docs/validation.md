# Validation report

physiqz 0.0.7, dopri5, rtol 1e-9. Errors are relative.

| Model | Case | Checked against | Error | Tolerance | Result |
|---|---|---|---|---|---|
| mechanics.projectile | ground launch | exact solution | 1.6e-15 | 1e-12 | pass |
| mechanics.projectile | ground launch | energy | 2.5e-16 | 1e-12 | pass |
| mechanics.projectile | from a cliff, downwards | exact solution | 4.6e-16 | 1e-12 | pass |
| mechanics.projectile | from a cliff, downwards | energy | 5.0e-16 | 1e-12 | pass |
| mechanics.incline | slides back | exact solution | 8.2e-16 | 1e-12 | pass |
| mechanics.incline | comes to rest | exact solution | 3.6e-16 | 1e-12 | pass |
| mechanics.incline | released from rest | exact solution | 4.2e-16 | 1e-12 | pass |
| mechanics.bouncing_ball | inelastic | exact solution | 1.3e-14 | 1e-9 | pass |
| mechanics.bouncing_ball | elastic | exact solution | 5.7e-15 | 1e-9 | pass |
| mechanics.bouncing_ball | elastic | specific energy | 9.1e-16 | 1e-9 | pass |
| mechanics.rocket | flight and fall | exact solution | 1.2e-8 | 1e-7 | pass |
| mechanics.rocket | free space | exact solution | 4.4e-9 | 1e-7 | pass |
| mechanics.oscillator | undamped | exact solution | 1.8e-8 | 1e-6 | pass |
| mechanics.oscillator | undamped | energy | 3.6e-8 | 1e-6 | pass |
| mechanics.oscillator | underdamped | exact solution | 3.8e-9 | 1e-6 | pass |
| mechanics.oscillator | critically damped | exact solution | 4.7e-10 | 1e-6 | pass |
| mechanics.oscillator | overdamped | exact solution | 1.7e-9 | 1e-6 | pass |
| mechanics.oscillator | driven | exact solution | 3.3e-9 | 1e-6 | pass |
| mechanics.oscillator | resonance without damping | exact solution | 8.5e-9 | 1e-6 | pass |
| mechanics.coupled_oscillators | beats | exact solution | 5.0e-8 | 1e-6 | pass |
| mechanics.coupled_oscillators | beats | energy | 1.0e-7 | 1e-6 | pass |
| mechanics.coupled_oscillators | unequal | exact solution | 1.2e-8 | 1e-6 | pass |
| mechanics.coupled_oscillators | unequal | energy | 1.2e-8 | 1e-6 | pass |
| mechanics.coupled_oscillators | free molecule | exact solution | 1.8e-8 | 1e-6 | pass |
| mechanics.coupled_oscillators | free molecule | energy | 3.9e-8 | 1e-6 | pass |
| mechanics.pendulum | small swing | exact solution | 8.8e-9 | 1e-6 | pass |
| mechanics.pendulum | small swing | energy / (m L^2) | 1.8e-8 | 1e-6 | pass |
| mechanics.pendulum | 60 degrees | exact solution | 3.1e-8 | 1e-6 | pass |
| mechanics.pendulum | 60 degrees | energy / (m L^2) | 2.3e-8 | 1e-6 | pass |
| mechanics.pendulum | 170 degrees | exact solution | 4.8e-7 | 1e-5 | pass |
| mechanics.pendulum | 170 degrees | energy / (m L^2) | 5.1e-9 | 1e-5 | pass |
| mechanics.pendulum | over the top | energy / (m L^2) | 1.1e-8 | 1e-6 | pass |
| mechanics.double_pendulum | chaotic | energy | 1.5e-8 | 1e-6 | pass |
| mechanics.double_pendulum | small swing | energy | 3.1e-8 | 1e-6 | pass |
| mechanics.kepler | Earth | exact solution | 5.4e-8 | 1e-6 | pass |
| mechanics.kepler | Earth | specific energy | 2.8e-9 | 1e-6 | pass |
| mechanics.kepler | Earth | specific angular momentum | 4.3e-9 | 1e-6 | pass |
| mechanics.kepler | circular | exact solution | 5.4e-8 | 1e-6 | pass |
| mechanics.kepler | circular | specific energy | 2.8e-9 | 1e-6 | pass |
| mechanics.kepler | circular | specific angular momentum | 4.2e-9 | 1e-6 | pass |
| mechanics.kepler | comet, e = 0.9 | exact solution | 9.9e-6 | 1e-4 | pass |
| mechanics.kepler | comet, e = 0.9 | specific energy | 1.1e-9 | 1e-4 | pass |
| mechanics.kepler | comet, e = 0.9 | specific angular momentum | 7.3e-9 | 1e-4 | pass |
| mechanics.kepler | low Earth satellite | exact solution | 5.4e-8 | 1e-6 | pass |
| mechanics.kepler | low Earth satellite | specific energy | 2.8e-9 | 1e-6 | pass |
| mechanics.kepler | low Earth satellite | specific angular momentum | 4.3e-9 | 1e-6 | pass |
| mechanics.rigid_body | tennis racket | energy | 1.9e-9 | 1e-5 | pass |
| mechanics.rigid_body | tennis racket | angular momentum, lab x | 2.0e-8 | 1e-5 | pass |
| mechanics.rigid_body | tennis racket | angular momentum, lab y | 7.7e-8 | 1e-5 | pass |
| mechanics.rigid_body | tennis racket | angular momentum, lab z | 3.4e-8 | 1e-5 | pass |
| mechanics.rigid_body | tennis racket | quaternion norm | 2.3e-8 | 1e-5 | pass |
| mechanics.rigid_body | symmetric top | exact solution | 2.1e-9 | 1e-6 | pass |
| mechanics.rigid_body | symmetric top | energy | 1.4e-9 | 1e-6 | pass |
| mechanics.rigid_body | symmetric top | angular momentum, lab x | 1.6e-8 | 1e-6 | pass |
| mechanics.rigid_body | symmetric top | angular momentum, lab y | 3.0e-8 | 1e-6 | pass |
| mechanics.rigid_body | symmetric top | angular momentum, lab z | 4.2e-10 | 1e-6 | pass |
| mechanics.rigid_body | symmetric top | quaternion norm | 1.6e-8 | 1e-6 | pass |
| assembly.planar | thrown ball with drag and wind | mechanics.projectile | 6.5e-10 | 1e-6 | pass |
| assembly.planar | block up and down a slope | mechanics.incline | 1.4e-15 | 1e-6 | pass |
| assembly.planar | bouncing ball | mechanics.bouncing_ball | 9.9e-16 | 1e-6 | pass |
| assembly.planar | driven oscillator with damping | mechanics.oscillator | 9.5e-9 | 1e-6 | pass |
| assembly.planar | two masses between three springs | mechanics.coupled_oscillators | 1.9e-7 | 1e-6 | pass |
| assembly.planar | pendulum over the top | mechanics.pendulum | 1.7e-6 | 1e-5 | pass |
| assembly.planar | double pendulum | mechanics.double_pendulum | 3.0e-8 | 1e-5 | pass |
| problems | weights over a pulley | assembly.planar | 2.3e-16 | 1e-6 | pass |
| problems | block sliding down a slope | mechanics.incline | 2.8e-16 | 1e-6 | pass |
| problems | spring and mass | mechanics.oscillator | 1.7e-9 | 1e-6 | pass |
| problems | ball thrown from a height | mechanics.projectile | 4.9e-16 | 1e-6 | pass |
| problems | capacitor on a battery | circuit.lumped | 5.0e-13 | 1e-6 | pass |
| problems | coil on a battery | circuit.lumped | 4.1e-13 | 1e-6 | pass |
| problems | battery with a load | circuit.lumped | 3.1e-16 | 1e-6 | pass |
| problems | two batteries in two loops | circuit.lumped | 0.0e0 | 1e-6 | pass |

72 checks, 0 failed
