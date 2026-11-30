import fs from 'node:fs';
fs.mkdirSync('public/audio',{recursive:true});
const rate=32000;
const profiles={air:{notes:[440,659.255,880],duration:.58,tone:'sine'},glass:{notes:[784,987.767,1174.659],duration:.62,tone:'bell'},digital:{notes:[523.251,659.255,783.991],duration:.38,tone:'digital'},soft:{notes:[261.626,329.628,391.995],duration:.64,tone:'soft'}};
for(const[name,p]of Object.entries(profiles))for(const event of ['connect','disconnect']){
 const notes=event==='connect'?p.notes:[...p.notes].reverse(),count=Math.ceil(rate*p.duration),data=Buffer.alloc(count*2);
 for(let i=0;i<count;i++){const time=i/rate;let value=0;notes.forEach((frequency,index)=>{const start=index*(p.duration*.18),t=time-start;if(t<0)return;const attack=Math.min(1,t/.018),release=Math.exp(-t/(p.duration*.24));let wave=Math.sin(2*Math.PI*frequency*t);if(p.tone==='bell')wave=.72*wave+.2*Math.sin(2*Math.PI*frequency*2.01*t)+.08*Math.sin(2*Math.PI*frequency*3.97*t);if(p.tone==='digital')wave=.8*wave+.15*Math.sin(2*Math.PI*frequency*3*t)+.05*Math.sin(2*Math.PI*frequency*5*t);if(p.tone==='soft')wave=.85*wave+.15*Math.sin(2*Math.PI*frequency*.5*t);value+=wave*attack*release*.115;});const end=Math.min(1,(p.duration-time)/.06);data.writeInt16LE(Math.round(Math.max(-1,Math.min(1,value*end))*32767),i*2);}
 const wav=Buffer.alloc(44+data.length);wav.write('RIFF',0);wav.writeUInt32LE(36+data.length,4);wav.write('WAVEfmt ',8);wav.writeUInt32LE(16,16);wav.writeUInt16LE(1,20);wav.writeUInt16LE(1,22);wav.writeUInt32LE(rate,24);wav.writeUInt32LE(rate*2,28);wav.writeUInt16LE(2,32);wav.writeUInt16LE(16,34);wav.write('data',36);wav.writeUInt32LE(data.length,40);data.copy(wav,44);fs.writeFileSync(`public/audio/${name}-${event}.wav`,wav);
}
console.log('Generated four original connection/disconnection sound pairs.');
