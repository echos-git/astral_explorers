# Aerodynamics and heat in Klone Space Program

Klone Space Program is a spacecraft construction and flight game. In the current single-craft prototype, the player builds a vehicle from parts, launches from Vale, and can transfer to and land on its airless moon, Lune. Vale's atmosphere ends at 70 km in the game. The expanded model should make choices like fin placement, fairing separation and heat shielding matter while keeping flight simulation fast enough for interactive play. [Playable mission and current physics](../README.md)

Today, each part computes drag from its air-relative velocity. Adjacent axial faces shield their shared area, and the Atlas engine's movable fins use a simple pressure approximation. The model below is the **planned post-MVP baseline**. Its aerodynamic tables and heating curves still need to be chosen and validated. [Current airframe code](../src/airframe.rs) · [Simulation rules §7](../design/simulation.md) · [Work plan, tasks 22 and 42](../WORK_PLAN.md)

## Aerodynamic forces and moments

**Evaluate loads on each exposed part and wing strip.** A wing strip is a short spanwise section with its own area, local orientation and point of application. Each element sees the velocity of its own point relative to the air. In a planet-centered inertial frame, for an element fixed to a rigid craft, that is

$$
\mathbf u_i =
\mathbf V_{\mathrm{CM}} + \boldsymbol\omega \times \mathbf r_i
- \boldsymbol\Omega \times \mathbf x_i .
$$

Here $\mathbf V_{\mathrm{CM}}$ is the velocity of the craft's center of mass, $\boldsymbol\omega$ is its angular velocity, $\mathbf r_i$ points from the center of mass to the element, $\boldsymbol\Omega$ is the planet's angular velocity, and $\mathbf x_i$ is the element's position relative to the planet's center. The last term is the velocity of the co-rotating air. Rotating the craft can therefore change the flow at a fin even when the center-of-mass velocity stays fixed. The baseline atmosphere is still in the planet's rotating frame, with density tapering smoothly to zero at its defined top. [Simulation rules §1 and §7](../design/simulation.md) · [P4a, aerodynamic loads](reports/P4.md)

Dynamic pressure is $q_i=\tfrac12\rho_i|\mathbf u_i|^2$ and Mach number is $M_i=|\mathbf u_i|/a_i$, where $\rho_i$ is local air density and $a_i$ is local speed of sound. For an exposed wing strip with reference area $S_i$, the drag magnitude is $q_i S_i C_D$ and the signed lift is $q_i S_i C_L$. Look up coefficients by Mach and local incidence, such as angle of attack relative to the strip chord. A deflected control surface changes the local geometry used to evaluate its load. The tables are intended to cover transonic behavior and stall with bounded values. These ranges need dedicated data and tests. [P4a, coefficient tables and their limits](reports/P4.md)

Apply drag opposite $\mathbf u_i$ and lift in the appropriate direction perpendicular to it. Sum the forces and their moments $\mathbf r_i\times\mathbf F_i$ about the current center of mass, with any separately modeled aerodynamic couples added directly. For example, a 400 N force acting perpendicular to a 2 m lever arm supplies 800 N·m of moment. Fuel burn can change that lever arm without changing the wing's shape. Keeping track of load locations also gives the structural model the forces on individual parts. [Simulation rules §7](../design/simulation.md) · [P4a, load and moment checks](reports/P4.md)

## Shielding and geometry updates

Start with directional occlusion and explicit closed-bay checks. A fin inside a closed bay contributes no direct aerodynamic load. Once the bay opens, evaluate which surfaces are exposed before applying the next loads. A small geometry change can uncover a distant surface, so a cache update has to follow the exposure change as well as the edited part. Staging, deployment, deformation and a changed direction of airflow can all invalidate exposure. Reuse geometry and coefficients where valid, then compute forces from live flow and moment arms. [Simulation rules §7](../design/simulation.md) · [P4 independent review](checks/P4-by-W5.md)

Ferram Aerospace Research (FAR), a Kerbal Space Program mod, is a reference for deriving exposure and cross-sections from assembled geometry. The project would compare cross-section or voxel-based baking if the part-and-strip baseline misses design-relevant behavior, such as a shielding change that materially affects trim. Compare a full rebuild with an incremental update at the same force and moment accuracy, including the slow frames immediately after staging. [P4a, FAR and other comparators](reports/P4.md) · [Work plan, task 42](../WORK_PLAN.md)

## Heating, cooling and conduction

**Start with one temperature per part.** Each part has a heat capacity $C_i$ in J/K. A prescribed atmospheric entry heat flux in W/m², acting over exposed area, produces absorbed power in W. The research cites Sutton–Graves as a reference for the steep dependence of stagnation-point heating on relative speed. The gameplay entry curve and its coefficients are open. Applying a stagnation-point result to an entire vehicle would require a separate model and evidence. [P4b, entry heating and thermal models](reports/P4.md)

With constant heat capacity and an effective radiative sink, the planned balance can be written as

$$
C_i\frac{dT_i}{dt}
=
P_{\mathrm{absorbed},i}
+\sum_j G_{ij}(T_j-T_i)
-\epsilon_i\sigma A_{\mathrm{rad},i}(T_i^4-T_{\mathrm{env}}^4).
$$

$T_i$ and the effective sink temperature $T_{\mathrm{env}}$ are in kelvin. $P_{\mathrm{absorbed},i}$ includes entry heating and other modeled environmental inputs. $G_{ij}$ is the conductance in W/K between connected parts. The radiation term uses emissivity $\epsilon_i$, the Stefan–Boltzmann constant $\sigma$ and radiating area $A_{\mathrm{rad},i}$. Count each link once, adding to one part exactly the energy removed from the other. A shield can reduce incident heating while a connection still conducts heat into the protected part. In vacuum, entry heating vanishes and radiation and conduction can continue during an otherwise unchanged orbital coast. [Simulation rules §7](../design/simulation.md) · [P4b, energy accounting](reports/P4.md)

Integrate power over time to update energy in joules. In the lossless check, a 10,000 J/K part that absorbs 500 kJ warms by 50 K. With cooling enabled, delivering the same energy in one short pulse or two separated pulses can yield different peak temperatures. Resolve exposure and connection changes at their event times. If a threshold is reached exactly when a part enters shadow, the energy absorbed up to that instant still counts. Use stable substeps or an implicit update when conduction is too fast for the ordinary step. Add a separate skin temperature only if temperature lag or insulation changes a player decision. [P4b, thermal fixtures](reports/P4.md) · [P5d, threshold example](reports/P5.md)

## How the model will be checked

| Check | What to measure |
|---|---|
| Symmetric rocket and wing incidence sweep | Compare forces and restoring moments under mirrored conditions. Match reference Mach, Reynolds number and incidence where data permit. The project validation grid starts at Mach 0.3, 0.8, 1.0, 1.2, 2 and 5, with incidence from −20° to +20° in 2° steps. |
| Staging, closed bay and control deployment | Check which surfaces become exposed, the direction and location of forces, the resulting torque and the cost of refreshing geometry. |
| Heat pulse, shadow and severed conductive link | Check absorbed and lost energy, convergence of peak temperature under step refinement, first threshold crossings and zero transfer across a link after it is cut. |

The test grid specifies what to evaluate. Validated ranges will depend on matched reference data and agreement within those ranges. Detailed fluid simulation, wind and weather are deferred. [Validation T06–T07](../design/validation.md) · [Project scope](../README.md)
