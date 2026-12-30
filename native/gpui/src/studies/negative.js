waterLoop({center:[-22,15],baseY:48});
fold({seconds:14});
inSeconds(1,"announce('Q at the wheel for stairs. Wait for the clock.')","Reveal the wheel");
onFold("timeScale(1.2);if(w.environment.cascade.flow<0)stairs({side:8,steps:14});else mobius({radius:8})","Choose the path");
onFold("announce('One lap lights the negative.')","Give the signal");
onLap(1,`safelight(true);timeScale(${w.timeScale});unfold(5);sky({horizon:'#ff4032'});shower('petals',{color:'#ff4b44',speed:-1,scale:2})`,"Light the negative");
onLap(1,"announce('E to return. Examine the glass negative.')","Return to the archive");
