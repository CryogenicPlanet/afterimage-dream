const w={cars:true,heat:true,leak:"",held:false,cancelled:false,rain:0,power:true,emergency:false,roof:true,repeat:false,tilt:0,snow:0,gravity:1,speed:1,wind:0,sky:0xffbd83,delay:0,board:"",announcement:"",fog:0,light:1,rate:1,objects:[]};
Object.seal(w);
function add(asset,x,y,z,scale=1,rotation=0,color=0xffc766){
 if(w.objects.length>=100)throw Error();
 w.objects.push({asset,x,y,z,scale,rotation,color});
}
const weather={
 leak(place="platform"){w.roof=true;w.leak=place},
 repair(){w.leak=""},
 rain({intensity=1}={}){w.rain=intensity;w.snow=0},
 snow({intensity=1}={}){w.snow=intensity;w.rain=0},
 clear(){w.snow=w.rain=0}
};
function stationAt(seconds){
 return {
  taxis:{close(){w.cars=false},open(){w.cars=true}},
  heaters:{off(){w.heat=false},on(){w.heat=true}},
  service:{
    hold(message){setService("held",0,message)},
    cancel(message){setService("cancelled",0,message)},
    fake(message){serviceEdited=true;w.announcement=message},
    extend(minutes,message){setService("timed",w.delay+minutes,message)},
    delay(minutes,message){setService("timed",minutes,message)}
  },
  power:{disconnect(){w.power=false;w.emergency=seconds>=3},restore(){w.power=true;w.emergency=false}},
  emergencyLights:{activateAfter(delay){w.emergency=seconds>=delay}},
  platform:{repeat(count){w.repeat=count===Infinity}},
  gravity:{rotate(degrees,duration=0){w.tilt=degrees*(duration>0?Math.min(1,seconds/duration):1)}}
 };
}
const over=seconds=>seconds;

let serviceEdited=false;
function setService(status,minutes,message){
 serviceEdited=true;
 w.held=status==="held";
 w.cancelled=status==="cancelled";
 w.delay=minutes;
 w.board="";
 if(message)w.announcement=message;
}
// Reconcile legacy scripts once per edit, before subsequent weather or lighting layers.
function applyEdit(fn,t){
 const {announcement,board,delay,cancelled,held,heat,cars}=w;
 serviceEdited=false;
 fn(t);
 if(w.announcement!==announcement){
   const pa=w.announcement.toLowerCase();
   if(heat===w.heat && /heaters? (are |is )?(not working|broken|off|out of service)|no heat/.test(pa))w.heat=false;
   if(cars===w.cars && /no (rental )?(cars|taxis|cabs)|(?:cars|taxis|cabs) (are )?(unavailable|sold out)/.test(pa))w.cars=false;
 }
 if(serviceEdited)return;
 if(w.cancelled!==cancelled && w.cancelled){setService("cancelled",0);return}
 if(w.delay!==delay){w.held=w.cancelled=false;return}
 if(w.held!==held || w.cancelled!==cancelled)return;
 const text=(w.announcement!==announcement?w.announcement:w.board!==board?w.board:"").toLowerCase();
 if(!text || /\b(no delays?|not (?:been )?(?:delayed|cancelled|canceled)|may be|possible|other trains?)\b/.test(text))return;
 if(/\b(?:service resumes|back on schedule|now on time|delay is over)\b/.test(text))setService("timed",0);
 else if(/\bcancell?ed\b/.test(text))setService("cancelled",0);
 else if(/\b(?:delay(?:ed)?|running late|held until further notice)\b/.test(text)){
   const duration=text.match(/\b(\d+|one|an?)\s*[- ]?\s*(hours?|hrs?|minutes?|mins?)\b/);
   if(duration)setService("timed",(Number(duration[1])||1)*(/^(?:hour|hr)/.test(duration[2])?60:1));
   else setService("held",0);
 }
}
