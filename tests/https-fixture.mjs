// Loopback-only HTTPS target for the real Hysteria2 delay integration test.
import https from 'node:https';
import fs from 'node:fs';
const [certPath,keyPath,received]=process.argv.slice(2);
const server=https.createServer({cert:fs.readFileSync(certPath),key:fs.readFileSync(keyPath)},(request,response)=>{
  if(request.method==='HEAD'&&request.url==='/health')fs.writeFileSync(received,'verified');
  response.writeHead(204);response.end();
});
server.on('tlsClientError',error=>fs.writeFileSync(received+'.tls-error',String(error)));
server.listen(0,'127.0.0.1',()=>process.stdout.write(JSON.stringify({port:server.address().port})+'\n'));
