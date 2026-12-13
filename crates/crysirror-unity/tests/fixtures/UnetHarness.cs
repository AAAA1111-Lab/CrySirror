// SPDX-License-Identifier: MPL-2.0
using UnityEngine.Networking;
using T = UnityEngine.Networking.NetworkTransport;
#pragma warning disable 0618
public static class UnetHarness {
    static int signals, ready;
    static void Event(int host) {
        // Reenter the transport synchronously. A held transport lock deadlocks.
        if (T.IsStarted) signals++;
    }
    static void Ready(int h, int c) { if (h >= 0 && c > 0) ready++; }
    public static int Run() {
        signals = ready = 0;
        var global = new GlobalConfig();
        global.MaxHosts = 2;
        global.MaxPacketSize = 1800;
#if !EC
        global.NetworkEventAvailable = Event;
        global.ConnectionReadyForSend = Ready;
#endif
        T.Init(global);
        if (!T.IsStarted) return 1;
        var config = new ConnectionConfig();
        if (config.AddChannel(QosType.Reliable) != 0 || config.AddChannel(QosType.Unreliable) != 1) return 2;
#if !EC
        config.MakeChannelsSharedOrder(new System.Collections.Generic.List<byte>{0,1});
#endif
        config.InitialBandwidth=120000;
        var topology = new HostTopology(config, 3);
        int first = T.AddHost(topology, 23343);
        int second = T.AddHost(topology, 23344);
        if (first < 0 || second < 0 || first == second || T.AddHost(topology, 23345) >= 0) return 3;
        byte error;
        int c = T.Connect(first, "127.0.0.1", 23344, 0, out error);
        if (c <= 0 || error != 0) return 4;
        int h, peer, channel, count;
        var bytes = new byte[20];
        if (T.Receive(out h, out peer, out channel, bytes, 20, out count, out error) != NetworkEventType.ConnectEvent || h != first || peer != c || error != 0) return 5;
        if (T.ReceiveFromHost(second, out peer, out channel, bytes, 20, out count, out error) != NetworkEventType.ConnectEvent || peer <= 0 || error != 0) return 6;
        bytes[0] = 123;
        if (T.Send(first, c, 4, bytes, 1, out error) || error != (byte)NetworkError.WrongChannel) return 7;
        if (!T.QueueMessageForSending(first, c, 1, bytes, 1, out error) || error != 0) return 8;
        bytes[0] = 0;
        if (T.Receive(out h, out peer, out channel, bytes, 20, out count, out error) != NetworkEventType.Nothing || count != 0 || error != 0) return 9;
        if (T.GetOutgoingMessageQueueSize(first, out error) != 1) return 10;
        if (!T.SendQueuedMessages(first, c, out error) || error != 0) return 11;
        if (T.Receive(out h, out peer, out channel, bytes, 20, out count, out error) != NetworkEventType.DataEvent || error != 0 || h != second || bytes[0] != 123 || count != 1 || channel != 1) return 12;
        if (!T.StartSendMulticast(first, 0, bytes, 3, out error) || !T.SendMulticast(first, c, out error) || !T.FinishSendMulticast(first, out error)) return 13;
        if (T.Receive(out h, out peer, out channel, bytes, 1, out count, out error) != NetworkEventType.DataEvent || error != (byte)NetworkError.MessageToLong) return 14;
        if (T.GetOutgoingMessageCountForConnection(first, c, out error) != 2 || T.GetOutgoingUserBytesCount() != 4 || T.GetIncomingPacketCountForAllHosts() != 2) return 15;
        if (T.GetOutgoingMessageCountForHost(first,out error)!=2 || T.GetOutgoingMessageCount()!=2 ||
            T.GetOutgoingPacketCountForHost(first,out error)!=2 || T.GetOutgoingPacketCountForConnection(first,c,out error)!=2 ||
            T.GetOutgoingPacketCount()!=2 || T.GetIncomingPacketCount(second,peer,out error)!=2 ||
            T.GetOutgoingUserBytesCountForHost(first,out error)!=4 || T.GetOutgoingUserBytesCountForConnection(first,c,out error)!=4) return 26;
        if (T.GetOutgoingFullBytesCountForConnection(first,c,out error)!=T.GetOutgoingSystemBytesCountForConnection(first,c,out error)+4 ||
            T.GetOutgoingFullBytesCountForHost(first,out error)!=T.GetOutgoingSystemBytesCountForHost(first,out error)+4 ||
            T.GetOutgoingFullBytesCount()!=T.GetOutgoingSystemBytesCount()+4) return 27;
        if (T.GetIncomingPacketDropCountForAllHosts()!=0 || T.GetIncomingPacketLossCount(second,peer,out error)!=0 ||
            T.GetOutgoingPacketNetworkLossPercent(first,c,out error)!=0 || T.GetOutgoingPacketOverflowLossPercent(first,c,out error)!=0) return 28;
        if (T.GetAckBufferCount(first,c,out error)<=0 || T.GetRemoteDelayTimeMS(first,c,T.GetNetworkTimestamp(),out error)<0) return 29;
#if !EC
        if (T.GetHostPort(first)!=23343) return 30;
#endif
        T.SetBroadcastCredentials(second, 19, 7, 5, out error);
        if (error != 0 || !T.StartBroadcastDiscovery(first, 23344, 19, 7, 5, bytes, 3, 5000, out error) || !T.IsBroadcastDiscoveryRunning()) return 16;
        if (T.Receive(out h, out peer, out channel, bytes, 20, out count, out error) != NetworkEventType.BroadcastEvent || h != second) return 17;
        bytes[0] = 0;
        T.GetBroadcastConnectionMessage(second, bytes, 20, out count, out error);
        if (error != 0 || count != 3 || bytes[0] != 123) return 18;
        string address;
        int port;
        T.GetBroadcastConnectionInfo(second,out address,out port,out error);
        if (error!=0 || port!=23343 || address!="127.0.0.1") return 31;
        T.StopBroadcastDiscovery();
        if (T.IsBroadcastDiscoveryRunning()) return 19;
#if !EC
        if (signals < 5 || !T.NotifyWhenConnectionReadyForSend(first,c,1,out error) || ready != 1) return 20;
#endif
        if (!T.Disconnect(first, c, out error) || error != 0) return 21;
        if (T.Send(first,c,0,bytes,1,out error) || error != (byte)NetworkError.WrongConnection) return 22;
        if (T.ReceiveFromHost(second, out peer, out channel, bytes, 20, out count, out error) != NetworkEventType.DisconnectEvent) return 23;
        if (!T.RemoveHost(first) || T.RemoveHost(first)) return 24;
        if (!T.RemoveHost(second)) return 32;
        int left=T.AddHost(topology,23456);
        int right=T.AddHost(topology,23457);
        var sim=new ConnectionSimulatorConfig(2,4,3,5,100.0f);
        c=T.ConnectWithSimulator(left,"localhost",23457,0,out error,sim);
        if (error!=0 || c<=0 || T.GetCurrentRTT(left,c,out error)!=9) return 33;
        if (T.ReceiveFromHost(right,out peer,out channel,bytes,20,out count,out error)!=NetworkEventType.ConnectEvent) return 34;
        if (!T.Send(left,c,1,bytes,3,out error) || error!=0 ||
            T.GetOutgoingPacketNetworkLossPercent(left,c,out error)!=100 ||
            T.GetIncomingPacketLossCount(right,peer,out error)!=1) return 35;
        if (T.ReceiveFromHost(right,out peer,out channel,bytes,20,out count,out error)!=NetworkEventType.Nothing) return 36;
        if (T.Connect(left,"192.0.2.1",23457,0,out error)>0 || error==0) return 37;
        if (T.GetOutgoingPacketCountForHost(-1,out error)!=0 || error!=(byte)NetworkError.WrongHost) return 38;
        if (T.GetMaxAllowedBandwidth(left,c,out error)!=120000 || error!=0) return 39;
        T.Shutdown();
        T.Init();
        if (!T.IsStarted) return 40;
        T.AddSceneId(20);
        int scene=T.GetNextSceneId();
        if (scene<21 || T.GetNextSceneId()!=scene+1) return 41;
        var extra = new ConnectionConfig();
        extra.AddChannel(QosType.Reliable);
        extra.AddChannel(QosType.Unreliable);
        int special=topology.AddSpecialConnectionConfig(extra);
        first=T.AddHost(topology, 25430, "127.0.0.1");
        second=T.AddHost(topology, 25431, "127.0.0.1");
        if(first<0 || second<0 || special<=0)return 42;
        c=T.Connect(first,"127.0.0.1",25431,special,out error);
        if (c!=special || error!=0) return 43;
        if (!T.Send(first,c,0,bytes,2,out error) || error!=0) return 44;
        if (T.ReceiveFromHost(second,out peer,out channel,bytes,20,out count,out error)!=NetworkEventType.ConnectEvent) return 45;
        if (T.ReceiveFromHost(second,out peer,out channel,bytes,20,out count,out error)!=NetworkEventType.DataEvent || count!=2) return 46;
#if !AI
        UnityEngine.Networking.Types.NetworkID network;
        UnityEngine.Networking.Types.NodeID node;
        T.GetConnectionInfo(first,c,out address,out port,out network,out node,out error);
        if (port!=25431 || address!="127.0.0.1" || error!=0) return 47;
        if (T.GetIncomingMessageQueueSize(second,out error)!=0 || error!=0) return 48;
#endif
#if !KKS
        if (T.GetCurrentRtt(first,c,out error)!=0 || T.GetNetworkLostPacketNum(first,c,out error)!=0) return 49;
#endif
#if AI
        if (T.GetCurrentIncomingMessageAmount()<=0 || T.GetPacketSentRate(first,c,out error)<0) return 51;
#endif
        T.SetBroadcastCredentials(second,3,1,1,out error);
        if (!T.StartBroadcastDiscovery(first,25431,3,1,1,null,0,5000,out error)) return 52;
        if (T.ReceiveFromHost(second,out peer,out channel,bytes,20,out count,out error)!=NetworkEventType.BroadcastEvent) return 53;
        T.StopBroadcastDiscovery();
        // Port 0 skips the platform port-probe branch in these wrappers.
        int ws=T.AddWebsocketHost(topology,0);
        int ws2=T.AddWebsocketHost(topology,0,"127.0.0.1");
        if (ws<0 || ws2<0 || ws2==ws) return 54;
        var tls=new ConnectionConfig();
        tls.AddChannel(QosType.Reliable);
        tls.SSLCertFilePath="test.crt";
        tls.SSLPrivateKeyFilePath="test.key";
        tls.SSLCAFilePath="test.ca";
        if (T.AddWebsocketHost(new HostTopology(tls,1),0)>=0) return 55;
        T.Shutdown();
        return T.IsStarted ? 25 : 0;
    }
}
